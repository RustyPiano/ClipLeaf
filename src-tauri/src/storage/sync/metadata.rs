use super::*;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use tokio::sync::Notify;

pub(super) fn syncable(bytes: &[u8]) -> Result<bool> {
    let paths: Vec<PathBuf> = serde_json::from_slice(bytes).map_err(error)?;
    Ok(!paths.is_empty()
        && paths.iter().all(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(valid_filename)
        }))
}

pub(super) fn entries(bytes: &[u8]) -> Result<(Vec<PathBuf>, Vec<RemoteFile>)> {
    let paths: Vec<PathBuf> = serde_json::from_slice(bytes).map_err(error)?;
    let mut files = Vec::with_capacity(paths.len());
    for path in &paths {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| error("Invalid file name"))?;
        files.push(RemoteFile {
            name: name.to_owned(),
            bytes: 0,
            modified: None,
            directory: false,
        });
    }
    Ok((paths, files))
}

pub(super) struct Job {
    id: String,
    key: String,
    copy: Stamp,
    hash: String,
    paths: Vec<PathBuf>,
    files: Vec<RemoteFile>,
}

pub(super) fn pending(db: &Connection) -> Result<Vec<Job>> {
    let mut stmt = db.prepare(
        "SELECT c.id, s.key, json_extract(s.state,'$.copy.stamp'), c.content, c.content_hash
         FROM sync_dirty d CROSS JOIN clips c ON c.sync_key=d.key CROSS JOIN sync_stamps s ON s.key=d.key
         WHERE c.content_type='files' AND c.local_only=0 AND c.remote_files IS NULL
         AND json_array_length(s.state,'$.files')=0",
    )?;
    let rows = stmt.query_map([], |row| {
        let (paths, files) = entries(row.get_ref(3)?.as_blob()?)?;
        Ok(Job {
            id: row.get(0)?,
            key: row.get(1)?,
            copy: parse(row.get_ref(2)?.as_str()?)?,
            hash: row.get(4)?,
            paths,
            files,
        })
    })?;
    rows.collect()
}

impl Job {
    pub(super) fn read(mut self) -> Self {
        for (path, file) in self.paths.iter().zip(&mut self.files) {
            let Ok(meta) = path.metadata() else { continue };
            let Some(time) = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            else {
                continue;
            };
            file.modified = Some(time.as_secs_f64());
            file.bytes = meta.len();
            file.directory = meta.is_dir();
        }
        self
    }

    pub(super) fn commit(self, db: &Connection) -> Result<()> {
        let tx = db.unchecked_transaction()?;
        let Some(mut record) = state(&tx, &self.key)? else {
            return Ok(());
        };
        if stamp(&record.copy) != Some(&self.copy)
            || !record.files.is_empty()
            || !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1 AND sync_key=?2 AND local_only=0
             AND remote_files IS NULL AND content_hash=?3)",
                params![self.id, self.key, self.hash],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Ok(());
        }
        record.files = self.files;
        save(&tx, &record)?;
        mark_dirty(&tx, &self.key)?;
        tx.commit()
    }
}

pub(in crate::storage) struct Worker {
    pub(super) signal: Arc<Notify>,
    jobs: mpsc::Sender<Job>,
    ready: mpsc::Receiver<Job>,
}

impl Worker {
    pub(super) fn new(signal: Arc<Notify>) -> Self {
        let (jobs, requests) = mpsc::channel::<Job>();
        let (results, ready) = mpsc::channel();
        let wake = signal.clone();
        std::thread::spawn(move || {
            for job in requests {
                if results.send(job.read()).is_err() {
                    break;
                }
                wake.notify_one();
            }
        });
        Self {
            signal,
            jobs,
            ready,
        }
    }

    pub(super) fn poll(&self, db: &Connection) -> Result<()> {
        for job in self.ready.try_iter() {
            job.commit(db)?;
        }
        for job in pending(db)? {
            self.jobs.send(job).map_err(error)?;
        }
        Ok(())
    }
}
