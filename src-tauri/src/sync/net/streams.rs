use tokio::sync::{watch, Mutex};
use tokio::time::sleep;

use super::*;
use crate::sync::pacing::{Pacer, CLIPLEAF_RELAY_RATE, PUBLIC_RELAY_RATE};
use crate::sync::pairing::CLIPLEAF_RELAY_HOST;

const IDLE: Duration = Duration::from_secs(30);

pub(super) struct Outgoing {
    pub data: Vec<u8>,
    pub done: oneshot::Sender<()>,
}

pub struct Reader(RecvStream);

impl Reader {
    pub(super) async fn open(
        connection: &Connection,
        request: &FetchRequest,
    ) -> Result<Self, Error> {
        timeout(IDLE, async {
            let (mut send, recv) = connection
                .open_bi()
                .await
                .map_err(|_| Error::Disconnected)?;
            send.set_priority(2).map_err(|_| Error::Disconnected)?;
            frame::write(&mut send, request)
                .await
                .map_err(Error::Frame)?;
            send.finish().map_err(|_| Error::Disconnected)?;
            Ok(Self(recv))
        })
        .await
        .map_err(|_| Error::Timeout)?
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> Result<Option<usize>, Error> {
        timeout(IDLE, self.0.read(buf))
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Frame(frame::Error::Interrupted))
    }
}

struct Budget {
    start: Instant,
    pacer: Mutex<Pacer>,
}

pub struct Writer {
    send: SendStream,
    budget: Option<Arc<Budget>>,
    finished: bool,
}

impl Writer {
    pub async fn write_all(&mut self, mut bytes: &[u8]) -> Result<(), Error> {
        while !bytes.is_empty() {
            let mut len = bytes.len().min(64 * 1024);
            if let Some(budget) = &self.budget {
                let mut pacer = budget.pacer.lock().await;
                if pacer.relayed() {
                    len = len.min(4096);
                    let delay = pacer.reserve(budget.start.elapsed(), len);
                    drop(pacer);
                    if !delay.is_zero() {
                        sleep(delay).await;
                    }
                }
            }
            let n = timeout(IDLE, self.send.write(&bytes[..len]))
                .await
                .map_err(|_| Error::Timeout)?
                .map_err(|_| Error::Frame(frame::Error::Interrupted))?;
            if n == 0 {
                return Err(Error::Frame(frame::Error::Interrupted));
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), Error> {
        self.send.finish().map_err(|_| Error::Disconnected)?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.send.reset(1u32.into());
        }
    }
}

fn selected(connection: &Connection) -> Option<(iroh::TransportAddr, Path)> {
    connection
        .paths()
        .iter()
        .find(|p| p.is_selected())
        .map(|p| {
            (
                p.remote_addr().clone(),
                Path {
                    direct: p.is_ip(),
                    rtt: p.rtt(),
                },
            )
        })
}

fn relay_limit(addr: &iroh::TransportAddr, path: &Path) -> Option<u32> {
    if path.direct {
        return None;
    }
    match addr {
        iroh::TransportAddr::Relay(url) if url.host_str() == Some(CLIPLEAF_RELAY_HOST) => {
            Some(CLIPLEAF_RELAY_RATE)
        }
        _ => Some(PUBLIC_RELAY_RATE),
    }
}

async fn deliver(
    peer: &Peer,
    message: Message,
    events: &mpsc::UnboundedSender<Delivery>,
    permits: &Arc<Semaphore>,
) -> Result<(), Error> {
    frame::validate(&message).map_err(Error::Frame)?;
    let permit = permits
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| Error::Disconnected)?;
    events
        .send((
            Event::Message(peer.clone(), Box::new(message)),
            Some(permit),
        ))
        .map_err(|_| Error::Disconnected)
}

async fn receive(
    peer: &Peer,
    recv: &mut RecvStream,
    events: &mpsc::UnboundedSender<Delivery>,
    permits: &Arc<Semaphore>,
    progress: watch::Sender<u64>,
) -> Result<(), Error> {
    let mut have = false;
    let mut version = 0;
    loop {
        let message: Message = frame::read(recv, MAX_FRAME).await.map_err(Error::Frame)?;
        match message {
            Message::Changes { .. } => return Err(Error::Frame(frame::Error::Invalid)),
            Message::Have { .. } => {
                have = true;
                version += 1;
            }
            Message::Group { .. } => version += 1,
            _ => {}
        }
        deliver(peer, message, events, permits).await?;
        if have && *progress.borrow() < version {
            progress.send_replace(version);
        }
    }
}

async fn receive_history(
    peer: &Peer,
    connection: &Connection,
    events: &mpsc::UnboundedSender<Delivery>,
    permits: &Arc<Semaphore>,
    mut progress: watch::Receiver<u64>,
) -> Result<(), Error> {
    let mut recv = connection
        .accept_uni()
        .await
        .map_err(|_| Error::Disconnected)?;
    loop {
        let (after, message) = frame::read_history(&mut recv).await.map_err(Error::Frame)?;
        if after == 0 || !matches!(message, Message::Changes { .. }) {
            return Err(Error::Frame(frame::Error::Invalid));
        }
        progress
            .wait_for(|version| *version >= after)
            .await
            .map_err(|_| Error::Disconnected)?;
        deliver(peer, message, events, permits).await?;
    }
}

async fn transmit(send: &mut SendStream, mut rx: mpsc::Receiver<Outgoing>) -> Error {
    while let Some(message) = rx.recv().await {
        if send.write_all(&message.data).await.is_err() {
            break;
        }
        let _ = message.done.send(());
    }
    Error::Disconnected
}

async fn respond(
    peer: Peer,
    handler: Handler,
    send: SendStream,
    mut recv: RecvStream,
    budget: Arc<Budget>,
) -> Result<(), Error> {
    let mut writer = Writer {
        send,
        budget: None,
        finished: false,
    };
    let request: FetchRequest = timeout(HANDSHAKE, async {
        let request = frame::read(&mut recv, frame::SMALL_FRAME)
            .await
            .map_err(Error::Frame)?;
        if recv
            .read(&mut [0])
            .await
            .map_err(|_| Error::Disconnected)?
            .is_some()
        {
            return Err(Error::Frame(frame::Error::Invalid));
        }
        Ok(request)
    })
    .await
    .map_err(|_| Error::Timeout)??;
    if !matches!(request, FetchRequest::Content { .. }) {
        writer.budget = Some(budget);
    }
    writer
        .send
        .set_priority(if writer.budget.is_some() { 0 } else { 1 })
        .map_err(|_| Error::Cancelled)?;
    let stopped = writer.send.stopped();
    tokio::select! {
        _ = stopped => {}
        result = handler(peer, request, writer) => {
            if let Err(error) = result {
                log::debug!("sync fetch failed: {error:?}");
            }
        }
    }
    Ok(())
}

pub(super) async fn serve(
    peer: &Peer,
    candidate: Candidate,
    rx: mpsc::Receiver<Outgoing>,
    events: mpsc::UnboundedSender<Delivery>,
    permits: Arc<Semaphore>,
    handler: Handler,
) -> Error {
    let Candidate {
        connection,
        mut send,
        mut recv,
        reply,
        ..
    } = candidate;
    if let Some(round) = reply {
        if send.write_all(round.as_bytes()).await.is_err() {
            return Error::Disconnected;
        }
    }
    let mut previous = selected(&connection);
    let mut pacer = Pacer::default();
    if let Some((addr, path)) = &previous {
        log::debug!("sync path {addr:?}");
        pacer.observe(Duration::ZERO, relay_limit(addr, path), path.rtt);
    }
    if events
        .send((
            Event::Connected(peer.clone(), previous.as_ref().map(|(_, p)| *p)),
            None,
        ))
        .is_err()
    {
        return Error::Disconnected;
    }
    let budget = Arc::new(Budget {
        start: Instant::now(),
        pacer: Mutex::new(pacer),
    });
    let mut transfers = JoinSet::new();
    let mut paths = connection.paths_stream();
    let mut sample = interval(Duration::from_millis(500));
    let (progress, versions) = watch::channel(0);
    let read = receive(peer, &mut recv, &events, &permits, progress);
    let history = receive_history(peer, &connection, &events, &permits, versions);
    let write = transmit(&mut send, rx);
    tokio::pin!(read, write, history);
    loop {
        tokio::select! {
            Err(reason) = &mut read => return reason,
            Err(reason) = &mut history => return reason,
            reason = &mut write => return reason,
            snapshot = paths.next() => {
                if snapshot.is_none() {
                    return Error::Disconnected;
                }
                if let Some((addr, path)) = selected(&connection) {
                    if previous.as_ref().is_none_or(|(old, _)| *old != addr) {
                        log::debug!("sync path {addr:?}");
                        budget.pacer.lock().await.observe(budget.start.elapsed(), relay_limit(&addr, &path), path.rtt);
                        if events.send((Event::PathChanged(peer.clone(), path), None)).is_err() {
                            return Error::Disconnected;
                        }
                        previous = Some((addr, path));
                    }
                }
            }
            stream = connection.accept_bi(), if transfers.len() < 16 => {
                let Ok((send, recv)) = stream else { return Error::Disconnected };
                transfers.spawn(respond(peer.clone(), handler.clone(), send, recv, budget.clone()));
            }
            Some(result) = transfers.join_next(), if !transfers.is_empty() => match result {
                Ok(Ok(()) | Err(Error::Cancelled)) => {}
                Ok(Err(reason)) => return reason,
                Err(_) => return Error::Disconnected,
            },
            _ = sample.tick() => {
                if let Some((addr, path)) = selected(&connection) {
                    budget.pacer.lock().await.observe(budget.start.elapsed(), relay_limit(&addr, &path), path.rtt);
                }
            }
        }
    }
}
