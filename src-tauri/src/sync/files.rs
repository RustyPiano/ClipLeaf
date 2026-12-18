mod destination;
mod source;
pub(crate) use destination::{filenames, set_modified};

use super::{
    engine::Host,
    frame,
    net::{Link, Reader},
    wire::{FetchRequest, RemoteFile},
};
use crate::storage::{received::Target, ClipStorage};
use serde::{Deserialize, Serialize};
pub(super) use source::{serve, Catalog, Source};
use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{oneshot, watch},
    time::{sleep, timeout, timeout_at, Instant},
};

const CHUNK: usize = 65536;
const CHANGED: u32 = u32::MAX;
const MISSING: u32 = CHANGED - 1;
const FAILED: u32 = CHANGED - 2;
const IDLE: Duration = Duration::from_secs(30);
type Storage = Arc<Mutex<ClipStorage>>;

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export, rename = "RemoteFileStatus")]
pub struct Status {
    pub ready: bool,
    pub online: bool,
    pub changed: bool,
    #[ts(type = "number")]
    pub received: u64,
    #[ts(type = "number")]
    pub total: u64,
}

#[derive(Serialize, Deserialize)]
enum Reply {
    Item(Entry),
    Missing,
    Failed,
    End,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    root: usize,
    index: usize,
    name: String,
    relative: Vec<String>,
    bytes: u64,
    modified: i64,
    directory: bool,
    execute: u32,
    target: Option<Vec<String>>,
}

impl Entry {
    fn top(&self) -> RemoteFile {
        RemoteFile {
            name: self.name.clone(),
            bytes: self.bytes,
            directory: self.directory,
            modified: Some(self.modified as f64 / 1e9),
        }
    }
    fn size(&self) -> u64 {
        if self.directory || self.target.is_some() {
            0
        } else {
            self.bytes
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Failure {
    Retry,
    Changed,
    Missing,
    Space,
    Interrupted,
    Cancelled,
    Offline,
}

impl Failure {
    fn code(self) -> String {
        match self {
            Self::Missing => "remote_file_missing",
            Self::Space => "remote_no_space",
            Self::Cancelled => "remote_cancelled",
            Self::Offline => "remote_device_offline",
            _ => "remote_transfer_interrupted",
        }
        .into()
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        log::error!("File transfer: {e}");
        if matches!(
            e.kind(),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
        ) {
            Self::Space
        } else {
            Self::Interrupted
        }
    }
}
impl From<rusqlite::Error> for Failure {
    fn from(e: rusqlite::Error) -> Self {
        log::error!("File transfer database: {e}");
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
            Self::Space
        } else {
            Self::Interrupted
        }
    }
}
impl From<serde_json::Error> for Failure {
    fn from(_: serde_json::Error) -> Self {
        Self::Interrupted
    }
}
impl From<super::net::Error> for Failure {
    fn from(_: super::net::Error) -> Self {
        Self::Retry
    }
}

type Result<T> = std::result::Result<T, Failure>;

async fn read(reader: &mut Reader, mut buf: &mut [u8]) -> Result<()> {
    while !buf.is_empty() {
        let n = reader.read(buf).await?.ok_or(Failure::Retry)?;
        buf = &mut buf[n..];
    }
    Ok(())
}

async fn number(reader: &mut Reader) -> Result<u32> {
    let mut bytes = [0; 4];
    read(reader, &mut bytes).await?;
    Ok(u32::from_be_bytes(bytes))
}

async fn entry(reader: &mut Reader) -> Result<Option<Entry>> {
    let len = number(reader).await? as usize;
    if len > frame::SMALL_FRAME {
        return Err(Failure::Interrupted);
    }
    let mut data = vec![0; len];
    read(reader, &mut data).await?;
    match serde_json::from_slice(&data)? {
        Reply::Item(item) => Ok(Some(item)),
        Reply::End => Ok(None),
        Reply::Missing => Err(Failure::Missing),
        Reply::Failed => Err(Failure::Interrupted),
    }
}

fn different(a: &[RemoteFile], b: &[RemoteFile]) -> bool {
    a.len() != b.len()
        || a.iter().zip(b).any(|(x, y)| {
            x.name != y.name
                || x.directory != y.directory
                || x.bytes != y.bytes
                || match (x.modified, y.modified) {
                    (Some(l), Some(r)) => (l - r).abs() > 0.000001,
                    (l, r) => l != r,
                }
        })
}

async fn probe(link: &Link, target: &Target) -> Result<Vec<RemoteFile>> {
    let mut stream = link
        .fetch(&FetchRequest::FileList {
            key: target.key.clone().ok_or(Failure::Offline)?,
            expand: false,
        })
        .await?;
    let mut current = vec![];
    while let Some(item) = entry(&mut stream).await? {
        if !item.relative.is_empty()
            || item.root != current.len()
            || current.len() >= target.files.len()
        {
            return Err(Failure::Interrupted);
        }
        current.push(item.top());
    }
    if current.len() != target.files.len() {
        return Err(Failure::Missing);
    }
    Ok(current)
}

pub(super) async fn status(
    db: Storage,
    mut target: Target,
    link: Option<Link>,
) -> std::result::Result<Status, String> {
    let result = async {
        let mut ready = target.ready_paths()?.is_some();
        let mut online = false;
        let mut current = &target.files;
        let live;
        if let Some(link) = link {
            match timeout(Duration::from_secs(3), probe(&link, &target)).await {
                Ok(Ok(top)) => {
                    online = true;
                    live = top;
                    current = &live;
                    if ready && different(&target.download.top, current) {
                        let guard = db.lock().unwrap();
                        let latest = guard.file_target(&target.id)?;
                        if latest.stamp != target.stamp
                            || latest.download.top != target.download.top
                            || latest.root != target.root
                        {
                            return Err(Failure::Cancelled);
                        }
                        target.download = Default::default();
                        guard.save_download(&target)?;
                        destination::discard_ready(&target)?;
                        ready = false;
                    }
                }
                Err(_) | Ok(Err(Failure::Retry)) => {}
                Ok(Err(Failure::Missing)) if ready => {}
                Ok(Err(e)) => return Err(e),
            }
        }
        let same = !target.download.top.is_empty()
            && (!online || !different(current, &target.download.top));
        let total = if same {
            target.download.total
        } else if current.iter().any(|f| f.directory) {
            0
        } else {
            current
                .iter()
                .try_fold(0u64, |n, f| n.checked_add(f.bytes))
                .ok_or(Failure::Interrupted)?
        };
        Ok(Status {
            ready,
            online,
            changed: online && different(current, &target.files),
            received: if !same || (!ready && !target.download.names.is_empty()) {
                0
            } else {
                target.download.received
            },
            total,
        })
    }
    .await;
    result.map_err(Failure::code)
}

pub(super) struct Receiver {
    pub db: Storage,
    pub host: Arc<dyn Host>,
    pub target: Target,
    pub links: watch::Receiver<Option<Link>>,
    pub updates: watch::Sender<(u64, u64)>,
    pub cancel: oneshot::Receiver<()>,
}

struct Transfer {
    db: Storage,
    host: Arc<dyn Host>,
    target: Target,
    last_event: Option<Instant>,
    deadline: Instant,
    updates: watch::Sender<(u64, u64)>,
    listed: usize,
    verified: usize,
}

impl Receiver {
    pub fn run(self) -> std::result::Result<(), String> {
        let Self {
            db,
            host,
            target,
            mut links,
            updates,
            mut cancel,
        } = self;
        let mut transfer = Transfer {
            db,
            host,
            target,
            last_event: None,
            updates,
            deadline: Instant::now() + IDLE,
            listed: 0,
            verified: 0,
        };
        let result = tokio::runtime::Handle::current().block_on(async {
            tokio::select! {
                biased;
                _=&mut cancel=>Err(Failure::Cancelled),
                result=transfer.receive(&mut links)=>result,
            }
        });
        if result.is_err()
            && transfer.target.download.names.is_empty()
            && transfer.target.key.is_some()
        {
            if let Err(e) = transfer.db.lock().unwrap().save_download(&transfer.target) {
                log::warn!("Save file progress: {e}");
            }
        }
        result.map_err(Failure::code)
    }
}

impl Transfer {
    fn progress(&mut self) {
        let now = Instant::now();
        self.updates
            .send_replace((self.target.download.received, self.target.download.total));
        if self
            .last_event
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(100))
        {
            self.last_event = Some(now);
            self.host.progress(
                &self.target.id,
                self.target.download.received,
                self.target.download.total,
            );
        }
    }

    async fn receive(&mut self, links: &mut watch::Receiver<Option<Link>>) -> Result<()> {
        let mut started = false;
        let mut changes = 0;
        loop {
            let current = links.borrow_and_update().clone().filter(Link::current);
            let Some(link) = current else {
                if self.target.ready_paths()?.is_some() {
                    return Ok(());
                }
                if !started {
                    return Err(Failure::Offline);
                }
                timeout_at(self.deadline, links.changed())
                    .await
                    .map_err(|_| Failure::Interrupted)?
                    .map_err(|_| Failure::Cancelled)?;
                continue;
            };
            started = true;
            match self.attempt(&link).await {
                Err(reason @ (Failure::Retry | Failure::Changed)) => {
                    changes += usize::from(reason == Failure::Changed);
                    if changes > 5 || Instant::now() >= self.deadline {
                        return Err(Failure::Interrupted);
                    }
                    sleep(Duration::from_millis(100)).await;
                }
                other => return other,
            }
        }
    }

    async fn attempt(&mut self, link: &Link) -> Result<()> {
        let key = self.target.key.clone().ok_or(Failure::Offline)?;
        let mut stream = timeout_at(
            self.deadline,
            link.fetch(&FetchRequest::FileList {
                key: key.clone(),
                expand: true,
            }),
        )
        .await
        .map_err(|_| Failure::Interrupted)??;
        {
            let db = self.db.lock().unwrap();
            db.save_download(&self.target)?;
            destination::prepare(&self.target)?;
        }
        let mut plan = destination::Plan::new(&self.target)?;
        let mut top = vec![];
        while let Some(item) = timeout_at(self.deadline, entry(&mut stream))
            .await
            .map_err(|_| Failure::Interrupted)??
        {
            if item.relative.is_empty() {
                if item.root != top.len()
                    || self
                        .target
                        .files
                        .get(item.root)
                        .is_none_or(|f| f.name != item.name)
                {
                    return Err(Failure::Interrupted);
                }
                top.push(item.top());
            }
            plan.add(item)?;
            if plan.count > self.listed {
                self.listed = plan.count;
                self.deadline = Instant::now() + IDLE;
            }
        }
        if top.len() != self.target.files.len() {
            return Err(Failure::Missing);
        }
        if self.target.ready_paths()?.is_some() && !different(&self.target.download.top, &top) {
            return Ok(());
        }
        self.target.download = crate::storage::received::Download {
            top,
            total: plan.total,
            received: plan.received,
            names: vec![],
        };
        {
            let db = self.db.lock().unwrap();
            db.save_download(&self.target)?;
            destination::discard_ready(&self.target)?;
        }
        plan.check_space()?;
        self.progress();
        let mut buffer = vec![0; CHUNK];
        for idx in 0..plan.count {
            let file = plan.item(idx)?;
            if file.directory || file.target.is_some() {
                continue;
            }
            let mut output = plan.open(&file)?;
            let offset = output.metadata()?.len();
            let request = FetchRequest::File {
                key: key.clone(),
                index: file.index,
                offset,
                bytes: file.bytes,
                modified: file.top().modified,
            };
            let mut input = timeout_at(self.deadline, link.fetch(&request))
                .await
                .map_err(|_| Failure::Interrupted)??;
            let mut left = file.bytes.checked_sub(offset).ok_or(Failure::Interrupted)?;
            loop {
                let len = timeout_at(self.deadline, number(&mut input))
                    .await
                    .map_err(|_| Failure::Interrupted)??;
                match len {
                    0 if left == 0 => break,
                    MISSING => return Err(Failure::Missing),
                    CHANGED => {
                        drop(output);
                        plan.restart(&file)?;
                        return Err(Failure::Changed);
                    }
                    FAILED | 0 => return Err(Failure::Interrupted),
                    _ if len as usize > CHUNK || u64::from(len) > left => {
                        return Err(Failure::Interrupted)
                    }
                    _ => {}
                }
                let mut pending = len as usize;
                while pending > 0 {
                    use std::io::Write;
                    let n = timeout_at(self.deadline, input.read(&mut buffer[..pending]))
                        .await
                        .map_err(|_| Failure::Interrupted)??
                        .ok_or(Failure::Retry)?;
                    output.write_all(&buffer[..n])?;
                    left -= n as u64;
                    pending -= n;
                    self.deadline = Instant::now() + IDLE;
                    self.target.download.received += n as u64;
                    self.progress();
                }
            }
            if idx >= self.verified {
                self.verified = idx + 1;
                self.deadline = Instant::now() + IDLE;
            }
        }
        drop(stream);
        tokio::task::yield_now().await;
        let names = plan.assemble()?;
        let db = self.db.lock().unwrap();
        self.target.download.names = names;
        db.save_download(&self.target)?;
        plan.publish(&self.target)?;
        Ok(())
    }
}
