use anyhow::{anyhow, bail, ensure, Context, Result};
use bytes::BytesMut;
use iroh::endpoint::{RecvStream, SendStream};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::SeekFrom,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};
use tauri::Emitter;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    sync::{oneshot, watch},
    time::timeout,
};
use webrtc::data_channel::{DataChannel, DataChannelEvent};

use super::{
    content::{Header, History, Incoming, Outgoing, Source},
    Server, IDLE,
};

const STALL: Duration = Duration::from_secs(30);
const CHUNK: usize = 16384;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Request {
    Upload { header: Header },
    Download { id: String, offset: u64 },
}

struct Download {
    item: Outgoing,
    clip_id: String,
    sent: u64,
    total: u64,
    cancelled: watch::Receiver<bool>,
}

impl Download {
    fn percent(&self, offset: u64) -> u8 {
        ((self.sent + offset) * 100 / self.total.max(1)).min(99) as u8
    }
}

struct Offer {
    download: Arc<Download>,
    done: oneshot::Sender<Result<()>>,
}

struct Upload {
    header: Header,
    file: Option<Incoming>,
}

impl Upload {
    fn offset(&self) -> Result<u64> {
        let Some(file) = &self.file else {
            return Ok(self.header.size);
        };
        let size = file.byte_count()?;
        ensure!(size <= self.header.size, "Invalid offset");
        Ok(size)
    }
}

type Slot = Arc<tokio::sync::Mutex<Option<Upload>>>;

pub struct Transfers {
    pub history: History,
    activity: Mutex<SystemTime>,
    uploads: Mutex<HashMap<String, Slot>>,
    offers: Mutex<HashMap<String, Offer>>,
    sending: Mutex<HashMap<String, watch::Sender<bool>>>,
    pub pending: watch::Sender<Vec<Header>>,
}

impl Transfers {
    pub fn new(history: History) -> Self {
        Self {
            history,
            activity: Mutex::new(SystemTime::now()),
            uploads: Mutex::default(),
            offers: Mutex::default(),
            sending: Mutex::default(),
            pending: watch::channel(vec![]).0,
        }
    }
    pub fn touch(&self) {
        *self.activity.lock().unwrap() = SystemTime::now();
    }
    pub fn remaining(&self) -> Duration {
        IDLE.saturating_sub(self.activity.lock().unwrap().elapsed().unwrap_or_default())
    }
    pub fn cancel(&self) {
        self.offers.lock().unwrap().clear();
        self.pending.send_replace(vec![]);
        self.uploads.lock().unwrap().clear();
    }
    pub fn begin(&self, id: &str) -> Result<watch::Receiver<bool>> {
        let mut sending = self.sending.lock().unwrap();
        ensure!(!sending.contains_key(id), "Phone send already active");
        let (stop, cancelled) = watch::channel(false);
        sending.insert(id.to_owned(), stop);
        Ok(cancelled)
    }

    #[cfg(any(target_os = "macos", windows))]
    pub fn stop_pocket(&self) {
        for (id, stop) in self.sending.lock().unwrap().iter() {
            if id.starts_with("pocket:") {
                stop.send_replace(true);
            }
        }
    }

    pub fn stop(&self, id: &str) {
        if let Some(stop) = self.sending.lock().unwrap().get(id) {
            stop.send_replace(true);
        }
    }

    pub fn end(&self, id: &str) {
        self.sending.lock().unwrap().remove(id);
    }

    pub async fn send(
        &self,
        id: &str,
        items: Vec<Outgoing>,
        mut cancelled: watch::Receiver<bool>,
    ) -> Result<()> {
        let total = items.iter().map(|item| item.header.size).sum();
        let mut sent = 0;
        for item in items {
            ensure!(!*cancelled.borrow(), "Phone send cancelled");
            let header = item.header.clone();
            let (done, rx) = oneshot::channel();
            let download = Arc::new(Download {
                item,
                clip_id: id.to_owned(),
                sent,
                total,
                cancelled: cancelled.clone(),
            });
            let transfer = header.id.clone();
            sent += header.size;
            {
                let mut offers = self.offers.lock().unwrap();
                offers.insert(transfer.clone(), Offer { download, done });
                self.pending.send_modify(|headers| headers.push(header));
            }
            self.touch();
            tokio::select! {
                biased;
                result = rx => result.context("Phone disconnected")??,
                _ = cancelled.changed() => {
                    self.complete(&transfer, Err(anyhow!("Phone send cancelled")));
                    bail!("Phone send cancelled");
                }
            }
        }
        Ok(())
    }

    pub(super) fn complete(&self, id: &str, result: Result<()>) {
        if let Some(offer) = self.offers.lock().unwrap().remove(id) {
            self.pending
                .send_modify(|headers| headers.retain(|h| h.id != id));
            let _ = offer.done.send(result);
        }
    }
}

pub enum Pipe {
    Relay(SendStream, RecvStream),
    Direct(Arc<dyn DataChannel>),
    #[cfg(test)]
    Memory(tokio::io::DuplexStream),
}

impl Pipe {
    async fn read(&mut self, data: &mut [u8]) -> Result<()> {
        match self {
            #[cfg(test)]
            Self::Memory(stream) => {
                stream.read_exact(data).await?;
            }
            Self::Relay(_, recv) => recv.read_exact(data).await?,
            Self::Direct(channel) => loop {
                match channel.poll().await {
                    Some(DataChannelEvent::OnMessage(msg)) => {
                        ensure!(
                            !msg.is_string && msg.data.len() == data.len(),
                            "Invalid chunk"
                        );
                        data.copy_from_slice(&msg.data);
                        break;
                    }
                    Some(
                        DataChannelEvent::OnBufferedAmountLow
                        | DataChannelEvent::OnBufferedAmountHigh,
                    ) => continue,
                    _ => bail!("Direct channel closed"),
                }
            },
        }
        Ok(())
    }

    async fn write(&mut self, data: &[u8]) -> Result<()> {
        timeout(STALL, async {
            match self {
                #[cfg(test)]
                Self::Memory(stream) => stream.write_all(data).await?,
                Self::Relay(send, _) => send.write_all(data).await?,
                Self::Direct(channel) => channel.send(BytesMut::from(data)).await?,
            }
            anyhow::Ok(())
        })
        .await?
    }

    pub(super) async fn transfer(&mut self, server: &Arc<Server>) -> Result<()> {
        let mut size = [0; 4];
        self.read(&mut size).await?;
        let size = u32::from_be_bytes(size) as usize;
        ensure!((1..=4096).contains(&size), "Invalid request");
        let mut data = vec![0; size];
        timeout(STALL, self.read(&mut data)).await??;
        let transfers = &server.transfers;
        transfers.touch();
        let request: Request = serde_json::from_slice(&data)?;
        #[cfg(test)]
        {
            let route = if matches!(self, Self::Direct(_)) {
                "direct"
            } else {
                "relay"
            };
            match &request {
                Request::Upload { header } => println!(
                    "route {route} upload {:?} {} bytes",
                    header.kind, header.size
                ),
                Request::Download { id, offset } => {
                    println!("route {route} download {id} offset {offset}")
                }
            }
        }
        match request {
            Request::Upload { header } => {
                let id = header.id.clone();
                if let Err(e) = self.upload(server, header).await {
                    if e.is::<std::io::Error>() || e.is::<rusqlite::Error>() {
                        transfers.uploads.lock().unwrap().remove(&id);
                        self.write(&[0]).await?;
                    }
                    return Err(e);
                }
            }
            Request::Download { id, offset } => {
                let offer = transfers
                    .offers
                    .lock()
                    .unwrap()
                    .get(&id)
                    .map(|offer| offer.download.clone());
                if let Some(download) = offer {
                    let mut cancelled = download.cancelled.clone();
                    let result = tokio::select! {
                        biased;
                        _ = cancelled.wait_for(|stop| *stop) => bail!("Phone send cancelled"),
                        result = self.download(server, &download, offset) => result,
                    };
                    if let Err(e) = result {
                        if e.is::<std::io::Error>() {
                            transfers.complete(&id, Err(anyhow!("{e}")));
                        }
                        return Err(e);
                    }
                    transfers.complete(&id, Ok(()));
                } else {
                    self.write(&[0]).await?;
                }
            }
        }
        if let Self::Relay(send, _) = self {
            send.finish()?;
        }
        Ok(())
    }

    async fn upload(&mut self, server: &Arc<Server>, header: Header) -> Result<()> {
        header.validate()?;
        let transfers = &server.transfers;
        let slot = transfers
            .uploads
            .lock()
            .unwrap()
            .entry(header.id.clone())
            .or_default()
            .clone();
        let mut guard = slot.lock_owned().await;
        if guard.is_none() {
            *guard = Some(Upload {
                file: Some(transfers.history.temporary(header.kind)?),
                header: header.clone(),
            });
        }
        let partial = guard.as_mut().unwrap();
        ensure!(partial.header == header, "Changed upload");
        let mut offset = partial.offset()?;
        self.write(&[1]).await?;
        self.write(&(offset as u32).to_be_bytes()).await?;
        if let Some(body) = partial.file.as_mut() {
            let mut file;
            let target: &mut (dyn tokio::io::AsyncWrite + Unpin + Send) = match body {
                Incoming::Text(bytes) => bytes,
                Incoming::Binary(tmp) => {
                    file = File::from_std(tmp.reopen()?);
                    file.seek(SeekFrom::Start(offset)).await?;
                    &mut file
                }
            };
            let mut buffer = [0; CHUNK];
            while offset < header.size {
                let len = CHUNK.min((header.size - offset) as usize);
                timeout(STALL, self.read(&mut buffer[..len])).await??;
                target.write_all(&buffer[..len]).await?;
                target.flush().await?;
                offset += len as u64;
                transfers.touch();
            }
        }
        if let Some(file) = partial.file.take() {
            let phone = server.status().phone.context("Disconnected")?;
            let server = server.clone();
            let saved = tokio::task::spawn_blocking(move || {
                let result = server.transfers.history.receive(&header, file, &phone);
                if result.is_err() {
                    *guard = None;
                }
                result
            })
            .await?;
            if let Err(error) = saved {
                log::error!("Unable to store phone transfer: {error}");
                return self.write(&[0]).await;
            }
        }
        self.write(&[1]).await
    }

    async fn download(
        &mut self,
        server: &Server,
        download: &Download,
        mut offset: u64,
    ) -> Result<()> {
        let transfers = &server.transfers;
        let item = &download.item;
        let mut last = download.percent(offset.min(item.header.size));
        if let Self::Relay(send, _) = self {
            if item.header.kind == super::content::Kind::Text {
                send.set_priority(1)?;
            }
        }
        let size = item.header.size;
        ensure!(offset <= size, "Invalid download offset");
        let mut file = match &item.source {
            Source::File(path, modified) => {
                let mut file = File::open(path).await?;
                verify(&file, size, *modified).await?;
                file.seek(SeekFrom::Start(offset)).await?;
                Some(file)
            }
            Source::Bytes(_) => None,
        };
        self.write(&[1]).await?;
        let mut buffer = [0; CHUNK];
        while offset < size {
            let len = CHUNK.min((size - offset) as usize);
            let data = match &item.source {
                Source::File(..) => {
                    file.as_mut()
                        .unwrap()
                        .read_exact(&mut buffer[..len])
                        .await?;
                    &buffer[..len]
                }
                Source::Bytes(bytes) => &bytes[offset as usize..offset as usize + len],
            };
            self.write(data).await?;
            offset += len as u64;
            transfers.touch();
            let percent = download.percent(offset);
            if percent != last {
                last = percent;
                if let Some(app) = &transfers.history.app {
                    #[cfg(any(target_os = "macos", windows))]
                    if download.clip_id.starts_with("pocket:") {
                        crate::pocket::progress(app, &download.clip_id, percent);
                        continue;
                    }
                    if let Err(error) = app.emit(
                        "phone-send-progress",
                        (&server.session_id, &download.clip_id, percent),
                    ) {
                        log::warn!("Phone send progress: {error}");
                    }
                }
            }
        }
        if let (Some(file), Source::File(_, modified)) = (file, &item.source) {
            verify(&file, size, *modified).await?;
        }
        self.write(&[1]).await?;
        let mut receipt = [0];
        timeout(STALL, self.read(&mut receipt)).await??;
        ensure!(receipt == [1], "Download rejected");
        transfers.touch();
        Ok(())
    }
}

async fn verify(file: &File, size: u64, modified: SystemTime) -> std::io::Result<()> {
    let info = file.metadata().await?;
    if info.len() != size || info.modified()? != modified {
        return Err(std::io::Error::other("File changed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::{content::Kind, tests::header};
    use crate::phone::{tests::history, Access, Gate};

    #[tokio::test]
    async fn resume_upload_and_repeat_lost_receipt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let server = Arc::new(Server {
            session_id: "test".into(),
            computer: "desktop".into(),
            login_lock: Default::default(),
            access: Mutex::new(Access {
                gate: Gate::Connected {
                    phone: "Android".into(),
                    credential: "test".into(),
                },
                connection: None,
                generation: 1,
            }),
            transfers: Transfers::new(history(dir.path())),
            stopped: watch::channel(false).0,
            direct: watch::channel(0).0,
        });
        let bytes = vec![41; CHUNK + 7];
        let header = header(Kind::File, "example.bin", bytes.len() as u64);
        for (first, end) in [(0, CHUNK), (CHUNK, bytes.len()), (bytes.len(), bytes.len())] {
            let (mut client, stream) = tokio::io::duplex(CHUNK * 2);
            client.write_all(&bytes[first..end]).await?;
            client.shutdown().await?;
            let mut pipe = Pipe::Memory(stream);
            let result = pipe.upload(&server, header.clone()).await;
            assert_eq!(client.read_u8().await?, 1);
            assert_eq!(client.read_u32().await? as usize, first);
            if end < bytes.len() {
                assert!(result.is_err());
                assert!(!dir.path().join("example.bin").exists());
            } else {
                result?;
                assert_eq!(client.read_u8().await?, 1);
            }
        }
        assert_eq!(std::fs::read(dir.path().join("example.bin"))?, bytes);
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
        let db = server.transfers.history.db.lock().unwrap();
        assert_eq!(db.get_recent_clip_previews(10)?.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn cancelling_one_clip_withdraws_only_its_offer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let transfers = Transfers::new(history(dir.path()));
        let send = |id: &str| Outgoing {
            header: Header {
                id: id.to_owned(),
                ..header(Kind::Text, "", 3)
            },
            source: Source::Bytes(vec![1, 2, 3]),
        };
        let first = transfers.send("one", vec![send("a"), send("b")], transfers.begin("one")?);
        let second = transfers.send("two", vec![send("c")], transfers.begin("two")?);
        let check = async {
            assert_eq!(transfers.pending.borrow().len(), 2);
            assert_eq!(
                transfers.offers.lock().unwrap()["a"].download.percent(3),
                50
            );
            transfers.stop("one");
            transfers.complete("c", Ok(()));
        };
        let (first, second, _) = tokio::join!(biased; first, second, check);
        assert_eq!(first.unwrap_err().to_string(), "Phone send cancelled");
        second?;
        assert!(transfers.pending.borrow().is_empty());
        assert!(transfers.offers.lock().unwrap().is_empty());
        Ok(())
    }

    #[test]
    fn expires_without_activity() {
        let transfers = Transfers::new(History {
            db: Arc::new(Mutex::new(crate::storage::test_support::memory())),
            downloads: None,
            app: None,
        });
        *transfers.activity.lock().unwrap() = SystemTime::now() - Duration::from_secs(3600);
        assert_eq!(transfers.remaining(), Duration::ZERO);
        transfers.touch();
        assert!(transfers.remaining() > Duration::from_secs(3590));
    }
}
