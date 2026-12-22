use super::{io_to_rusqlite_error, string_to_rusqlite_error, ClipStorage};
use crate::sync::wire::{RemoteFile, Stamp};
use rusqlite::{params, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct RemoteFileInfo {
    pub name: String,
    #[ts(type = "number")]
    pub bytes: u64,
    pub directory: bool,
}

impl From<RemoteFile> for RemoteFileInfo {
    fn from(file: RemoteFile) -> Self {
        Self {
            name: file.name,
            bytes: if file.directory { 0 } else { file.bytes },
            directory: file.directory,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Download {
    pub names: Vec<String>,
    pub top: Vec<RemoteFile>,
    pub received: u64,
    pub total: u64,
}

pub struct Target {
    pub id: String,
    pub key: Option<String>,
    pub device: Option<String>,
    pub stamp: Option<Stamp>,
    pub files: Vec<RemoteFile>,
    pub root: PathBuf,
    pub download: Download,
}

pub(crate) fn valid_id(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok() && id.len() == 36
}

pub fn directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::from(io::ErrorKind::InvalidData)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

impl Target {
    pub fn ready_paths(&self) -> io::Result<Option<Vec<String>>> {
        if self.download.names.len() != self.files.len() {
            return Ok(None);
        }
        ready_paths(&self.root, &self.id, &self.download.names)
    }
}

pub(crate) fn ready_paths(
    root: &Path,
    id: &str,
    names: &[String],
) -> io::Result<Option<Vec<String>>> {
    let folder = root.join(id);
    if names.is_empty() || !valid_id(id) || !directory(root)? || !directory(&folder)? {
        return Ok(None);
    }
    let mut paths = Vec::new();
    for name in names {
        if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let path = folder.join(name);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() || meta.is_dir() => paths.push(
                path.into_os_string()
                    .into_string()
                    .map_err(|_| io::ErrorKind::InvalidData)?,
            ),
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    Ok(Some(paths))
}

pub(crate) fn remove_later(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for path in paths {
            if let Err(e) = fs::remove_dir_all(&path) {
                if e.kind() != io::ErrorKind::NotFound {
                    log::error!("Remove received files: {:?}", e.kind());
                }
            }
        }
    });
}

impl ClipStorage {
    pub fn file_target(&self, id: &str) -> Result<Target> {
        if !valid_id(id) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let files = self
            .remote_files(id)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        self.conn.query_row(
            "SELECT sync_key,source_device_id,json_extract(s.state,'$.copy.stamp'),download
            FROM clips c LEFT JOIN sync_stamps s ON c.sync_key=s.key WHERE c.id=?1",
            [id],
            |r| {
                let invalid = |e: serde_json::Error| string_to_rusqlite_error(e.to_string());
                Ok(Target {
                    id: id.into(),
                    root: self.data_dir.join("received"),
                    files,
                    key: r.get(0)?,
                    device: r.get(1)?,
                    stamp: r
                        .get_ref(2)?
                        .as_str_or_null()?
                        .map(serde_json::from_str)
                        .transpose()
                        .map_err(invalid)?,
                    download: r
                        .get_ref(3)?
                        .as_str_or_null()?
                        .map(serde_json::from_str)
                        .transpose()
                        .map_err(invalid)?
                        .unwrap_or_default(),
                })
            },
        )
    }

    pub fn check_sequence_files(&self, ids: &[String]) -> Result<()> {
        let mut stmt=self.conn.prepare("SELECT id FROM clips WHERE remote_files IS NOT NULL AND id IN (SELECT value FROM json_each(?1))")?;
        for id in stmt.query_map([super::encode_file_paths(ids)], |r| r.get::<_, String>(0))? {
            if self.received_paths(&id?)?.is_none() {
                return Err(super::sync::remote_file_error());
            }
        }
        Ok(())
    }

    pub(super) fn received_paths(&self, id: &str) -> Result<Option<Vec<String>>> {
        self.file_target(id)?
            .ready_paths()
            .map_err(io_to_rusqlite_error)
    }

    pub fn save_download(&self, target: &Target) -> Result<()> {
        let data = serde_json::to_string(&target.download)
            .map_err(|e| string_to_rusqlite_error(e.to_string()))?;
        let stamp = target
            .stamp
            .as_ref()
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM discarded_files JOIN clips USING(id) WHERE id=?1)",
            [&target.id],
            |row| row.get::<_, bool>(0),
        )? {
            let mut removed = Vec::new();
            let result = self.discard_received_id(&target.id, &mut removed);
            remove_later(removed);
            result?;
        }
        let changed=self.conn.execute(
            "UPDATE clips SET download=?1 WHERE id=?2 AND sync_key=?3 AND EXISTS(
            SELECT 1 FROM sync_stamps WHERE key=?3 AND json_extract(state,'$.copy.stamp.time')=?4
            AND json_extract(state,'$.copy.stamp.device')=?5 AND json_extract(state,'$.copy.stamp.seq')=?6)",
            params![data,target.id,target.key,stamp.time,stamp.device,stamp.seq],
        )?;
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    pub(super) fn discard_files(&self) {
        if self.discard_outputs().is_err() {
            log::error!("Could not clean exported files");
        }
        if self.discard_received().is_err() {
            log::error!("Could not read pending file cleanup");
        }
    }

    fn discard_received(&self) -> Result<()> {
        let keep = self
            .deleted
            .as_ref()
            .filter(|item| item.at.elapsed() < super::UNDO_DURATION)
            .map(|item| item.item.id.as_str());
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM discarded_files WHERE id IS NOT ?1")?;
        let ids = stmt
            .query_map([keep], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>>>()?;
        let mut removed = vec![];
        for id in ids {
            if self.discard_received_id(&id, &mut removed).is_err() {
                log::error!("Could not discard received files, will retry");
            }
        }
        remove_later(removed);
        Ok(())
    }

    fn discard_received_id(&self, id: &str, removed: &mut Vec<PathBuf>) -> Result<()> {
        let root = self.data_dir.join("received");
        if valid_id(id)
            && !self.data_dir.as_os_str().is_empty()
            && directory(&root).map_err(io_to_rusqlite_error)?
        {
            for name in [format!("{id}.part"), id.to_owned()] {
                let dest = root.join(format!("{}.discard", uuid::Uuid::new_v4()));
                match fs::rename(root.join(name), &dest) {
                    Ok(()) => removed.push(dest),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(io_to_rusqlite_error(e)),
                }
            }
        }
        self.conn
            .execute("DELETE FROM discarded_files WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn clean_received(&self) -> Result<()> {
        let root = self.data_dir.join("received");
        if !directory(&root).map_err(io_to_rusqlite_error)? {
            return Ok(());
        }
        let mut removed = vec![];
        let mut stmt = self.conn.prepare(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1 AND remote_files IS NOT NULL)",
        )?;
        for entry in fs::read_dir(root).map_err(io_to_rusqlite_error)? {
            let entry = entry.map_err(io_to_rusqlite_error)?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let id = name
                .strip_suffix(".part")
                .or_else(|| name.strip_suffix(".discard"))
                .unwrap_or(name);
            if valid_id(id)
                && (name.ends_with(".discard") || !stmt.query_row([id], |r| r.get::<_, bool>(0))?)
            {
                removed.push(entry.path());
            }
        }
        remove_later(removed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::test_support::{memory, test_item};

    #[test]
    fn committed_capture_keeps_only_failed_cleanup_for_retry() {
        let db = memory();
        db.conn
            .execute_batch(
                "INSERT INTO discarded_files VALUES ('blocked'), ('other');
                 CREATE TEMP TRIGGER block_cleanup BEFORE DELETE ON discarded_files
                 WHEN OLD.id='blocked' BEGIN SELECT RAISE(ABORT, 'busy'); END;",
            )
            .unwrap();
        db.insert(&test_item("new", b"text", 1, false, None), 10)
            .unwrap();
        let pending = || {
            db.conn
                .query_row("SELECT group_concat(id) FROM discarded_files", [], |row| {
                    row.get::<_, Option<String>>(0)
                })
                .unwrap()
        };
        assert_eq!(pending().as_deref(), Some("blocked"));
        db.conn.execute_batch("DROP TRIGGER block_cleanup").unwrap();
        db.discard_files();
        assert_eq!(pending(), None);
    }
}
