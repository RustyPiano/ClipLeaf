use super::{Entry, Reply, CHANGED, CHUNK, FAILED, MISSING};
use crate::sync::{
    frame,
    net::{Error, Writer},
    wire::FetchRequest,
};
use rusqlite::{params, Connection};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::UNIX_EPOCH,
};
use tokio::sync::mpsc;

type Listings = Arc<Mutex<BTreeMap<String, (uuid::Uuid, Connection)>>>;

#[derive(Clone, Default)]
pub(in crate::sync) struct Catalog(Listings);

pub(in crate::sync) struct Source {
    pub catalog: Catalog,
    pub paths: Vec<PathBuf>,
    pub links: bool,
    #[cfg(test)]
    pub host: Arc<dyn crate::sync::engine::Host>,
}

struct Listing {
    catalog: Catalog,
    key: String,
    token: uuid::Uuid,
}

impl Drop for Listing {
    fn drop(&mut self) {
        let mut listings = self.catalog.0.lock().unwrap();
        if listings
            .get(&self.key)
            .is_some_and(|(token, _)| *token == self.token)
        {
            listings.remove(&self.key);
        }
    }
}

type Output = mpsc::Sender<Vec<u8>>;

fn send(tx: &Output, data: Vec<u8>) -> io::Result<()> {
    tx.blocking_send(data)
        .map_err(|_| io::ErrorKind::BrokenPipe.into())
}

fn reply(tx: &Output, message: Reply) -> io::Result<()> {
    send(
        tx,
        frame::encode(&message, frame::SMALL_FRAME).map_err(|_| io::ErrorKind::InvalidData)?,
    )
}

fn timestamp(meta: &Metadata) -> io::Result<i64> {
    let time = meta.modified()?;
    let nanos = match time.duration_since(UNIX_EPOCH) {
        Ok(t) => t.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    };
    i64::try_from(nanos).map_err(io::Error::other)
}

fn name(path: &Path) -> io::Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .ok_or(io::ErrorKind::InvalidData.into())
}

struct Walker<'a> {
    tx: &'a Output,
    index: Option<Connection>,
    links: bool,
    next: usize,
}

impl Walker<'_> {
    fn visit(
        &mut self,
        root: usize,
        base: &Path,
        path: &Path,
        relative: Vec<String>,
    ) -> io::Result<()> {
        let link = !relative.is_empty() && path.symlink_metadata()?.is_symlink();
        let meta = match path.metadata() {
            Err(_) if link => return Ok(()),
            result => result?,
        };
        let mut target = None;
        if link {
            let resolved = path.canonicalize()?;
            if let Ok(within) = resolved.strip_prefix(base) {
                if self.links {
                    target = Some(
                        within
                            .iter()
                            .map(|s| {
                                s.to_str()
                                    .map(str::to_owned)
                                    .ok_or(io::ErrorKind::InvalidData)
                            })
                            .collect::<Result<_, _>>()?,
                    );
                } else if meta.is_dir() {
                    return Ok(());
                }
            } else if meta.is_dir() {
                return Ok(());
            }
        }
        if !meta.is_dir() && !meta.is_file() {
            if relative.is_empty() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            return Ok(());
        }
        #[cfg(unix)]
        let execute = {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode() & 0o111
        };
        #[cfg(not(unix))]
        let execute = 0;
        let modified = timestamp(&meta)?;
        let index = self.next;
        self.next += 1;
        let directory = meta.is_dir();
        let descend = directory && target.is_none() && self.index.is_some();
        if let Some(db) = &self.index {
            if !directory && target.is_none() {
                let resolved = path.canonicalize()?;
                db.execute(
                    "INSERT INTO files VALUES(?1,?2,?3,?4)",
                    params![
                        index,
                        path.to_str().ok_or(io::ErrorKind::InvalidData)?,
                        resolved.to_str().ok_or(io::ErrorKind::InvalidData)?,
                        modified
                    ],
                )
                .map_err(io::Error::other)?;
            }
        }
        let entry = Entry {
            root,
            index,
            name: name(path)?,
            relative: relative.clone(),
            bytes: meta.len(),
            modified,
            directory,
            execute,
            target,
        };
        reply(self.tx, Reply::Item(entry))?;
        if descend {
            for child in path.read_dir()? {
                let child = child?.path();
                let mut parts = relative.clone();
                parts.push(name(&child)?);
                self.visit(root, base, &child, parts)?;
            }
        }
        Ok(())
    }
}

impl Source {
    fn list(self, key: String, expand: bool, tx: &Output) -> io::Result<Option<Listing>> {
        let index = if expand {
            let db = Connection::open("").map_err(io::Error::other)?;
            db.execute_batch("CREATE TABLE files(id INTEGER PRIMARY KEY,path TEXT,canonical TEXT,modified INTEGER); BEGIN").map_err(io::Error::other)?;
            Some(db)
        } else {
            None
        };
        let mut walker = Walker {
            tx,
            index,
            links: self.links,
            next: 0,
        };
        for (root, path) in self.paths.iter().enumerate() {
            let base = if expand {
                path.canonicalize()?
            } else {
                PathBuf::new()
            };
            walker.visit(root, &base, path, vec![])?;
        }
        let listing = if let Some(db) = walker.index {
            db.execute_batch("COMMIT").map_err(io::Error::other)?;
            let mut listings = self.catalog.0.lock().unwrap();
            let token = uuid::Uuid::new_v4();
            listings.insert(key.clone(), (token, db));
            drop(listings);
            Some(Listing {
                catalog: self.catalog,
                token,
                key,
            })
        } else {
            None
        };
        reply(tx, Reply::End)?;
        Ok(listing)
    }

    fn file(&self, request: FetchRequest, tx: &Output) -> io::Result<u32> {
        let FetchRequest::File {
            key,
            index,
            bytes,
            offset,
            modified,
        } = request
        else {
            unreachable!()
        };
        let (path, canonical, nanos): (String, String, i64) = self
            .catalog
            .0
            .lock()
            .unwrap()
            .get(&key)
            .ok_or(io::ErrorKind::NotFound)?
            .1
            .query_row(
                "SELECT path,canonical,modified FROM files WHERE id=?1",
                [index],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(io::Error::other)?;
        let path = Path::new(&path);
        let matches = |m: Metadata| -> io::Result<bool> {
            Ok(m.is_file()
                && m.len() == bytes
                && timestamp(&m)? == nanos
                && path.canonicalize()? == Path::new(&canonical))
        };
        if offset > bytes
            || modified.is_none_or(|v| (v - nanos as f64 / 1e9).abs() > 0.000001)
            || !matches(path.metadata()?)?
        {
            return Ok(CHANGED);
        }
        let mut file = File::open(path)?;
        if !matches(file.metadata()?)? {
            return Ok(CHANGED);
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut left = bytes - offset;
        while left > 0 {
            let len = left.min(CHUNK as u64) as usize;
            let mut block = vec![0; len + 4];
            let n = file.read(&mut block[4..])?;
            if n == 0 {
                return Ok(CHANGED);
            }
            block[..4].copy_from_slice(&(n as u32).to_be_bytes());
            block.truncate(n + 4);
            send(tx, block)?;
            #[cfg(test)]
            if left == bytes - offset {
                self.host.sent_first_chunk(offset);
            }
            left -= n as u64;
        }
        let unchanged = matches(file.metadata()?)?;
        drop(file);
        if !matches(path.metadata()?)? || !unchanged {
            return Ok(CHANGED);
        }
        Ok(0)
    }
}

pub(in crate::sync) async fn serve(
    source: Option<Source>,
    request: FetchRequest,
    mut writer: Writer,
) -> Result<(), Error> {
    let (tx, mut rx) = mpsc::channel(4);
    let worker = tokio::task::spawn_blocking(move || -> io::Result<Option<Listing>> {
        match request {
            FetchRequest::FileList { key, expand } => {
                let result = source
                    .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
                    .and_then(|s| s.list(key, expand, &tx));
                match result {
                    Ok(listing) => Ok(listing),
                    Err(e) => {
                        reply(
                            &tx,
                            if e.kind() == io::ErrorKind::NotFound {
                                Reply::Missing
                            } else {
                                Reply::Failed
                            },
                        )?;
                        Ok(None)
                    }
                }
            }
            FetchRequest::File { .. } => {
                let code = match source.map(|s| s.file(request, &tx)) {
                    Some(Ok(code)) => code,
                    None => MISSING,
                    Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => MISSING,
                    Some(Err(_)) => FAILED,
                };
                send(&tx, code.to_be_bytes().to_vec())?;
                Ok(None)
            }
            _ => unreachable!(),
        }
    });
    while let Some(bytes) = rx.recv().await {
        writer.write_all(&bytes).await?
    }
    let listing = worker
        .await
        .map_err(|_| Error::Cancelled)?
        .map_err(|e| Error::Endpoint(e.to_string()))?;
    if listing.is_some() {
        std::future::pending::<()>().await;
    }
    writer.finish()
}
