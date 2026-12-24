use super::{
    received::{directory, valid_id},
    ClipStorage,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn output_extension(name: &str) -> Result<&str, String> {
    let path = Path::new(name);
    if path.file_name() != Some(std::ffi::OsStr::new(name)) || name.contains(['/', '\\', ':', '\0'])
    {
        return Err("Invalid filename".into());
    }
    path.extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| "Missing file extension".into())
}

impl ClipStorage {
    pub(super) fn export_bytes(&self) -> io::Result<u64> {
        let Some(root) = &self.output_root else {
            return Ok(0);
        };
        if !directory(root)? {
            return Ok(0);
        }
        let mut bytes = 0;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_name().to_str().is_some_and(valid_id) && entry.file_type()?.is_dir() {
                bytes += super::maintenance::directory_bytes(&entry.path())?;
            }
        }
        Ok(bytes)
    }

    pub fn attach_outputs(&mut self, cache: PathBuf) -> Result<(), String> {
        let root = cache.join("exports");
        self.conn
            .execute_batch(
                "CREATE TEMP TABLE discarded_outputs(id TEXT PRIMARY KEY);
             CREATE TEMP TRIGGER discard_output AFTER DELETE ON clips
             WHEN OLD.content_type IN ('text','image')
             BEGIN INSERT OR IGNORE INTO discarded_outputs VALUES(OLD.id); END;",
            )
            .map_err(|e| e.to_string())?;
        if directory(&root).map_err(|e| e.to_string())? {
            for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let name = entry.file_name();
                let Some(id) = name.to_str().filter(|id| valid_id(id)) else {
                    continue;
                };
                if !self.has_output_source(id)? {
                    remove(&entry.path());
                }
            }
        }
        self.output_root = Some(root);
        Ok(())
    }

    pub(crate) fn has_output_source(&self, id: &str) -> Result<bool, String> {
        let sql =
            "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1 AND content_type IN ('text','image'))";
        self.conn
            .query_row(sql, [id], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    pub(crate) fn image_output_info(&self, id: &str) -> Result<(usize, String), String> {
        self.conn.query_row(
            "SELECT output_size, image_version FROM clip_outputs WHERE id=?1 AND content_type='image'",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(|e| e.to_string())
    }

    pub(crate) fn processing_source(&self, id: &str) -> Result<(super::ClipItem, String), String> {
        let (bytes, version) = self.image_output_info(id)?;
        if bytes > 128 * 1024 * 1024 {
            return Err("Image exceeds pixel limit".into());
        }
        self.get_by_id(id)
            .map_err(|e| e.to_string())?
            .map(|item| (item, version))
            .ok_or_else(|| "Clip not found".into())
    }

    pub(super) fn remove_image_outputs(&self, id: &str) -> io::Result<()> {
        let Some(root) = &self.output_root else {
            return Ok(());
        };
        if !valid_id(id) || !directory(root)? {
            return Ok(());
        }
        let path = root.join(id);
        if directory(&path)? {
            fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    pub(super) fn discard_outputs(&self) -> rusqlite::Result<()> {
        let Some(root) = &self.output_root else {
            return Ok(());
        };
        let mut stmt = self.conn.prepare("SELECT id FROM discarded_outputs")?;
        for row in stmt.query_map([], |row| row.get::<_, String>(0))? {
            let id = row?;
            crate::output::invalidate_preview(&id);
            if valid_id(&id) {
                remove(&root.join(id));
            }
        }
        self.conn.execute("DELETE FROM discarded_outputs", [])?;
        Ok(())
    }

    pub fn output_path(&self, id: &str, name: &str) -> Result<PathBuf, String> {
        if !valid_id(id) {
            return Err("Invalid record ID".into());
        }
        output_extension(name)?;
        let root = self.output_root.as_ref().ok_or("Missing cache directory")?;
        Ok(root.join(id).join(name))
    }

    pub fn write_output(&self, id: &str, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = self.output_path(id, name)?;
        if !self.has_output_source(id)? {
            return Err("Clip not found".into());
        }
        write_cached(&path, bytes).map_err(|e| format!("Could not create file: {e}"))?;
        Ok(path)
    }
}

fn remove(path: &Path) {
    if let Err(e) = fs::remove_dir_all(path) {
        if e.kind() != io::ErrorKind::NotFound {
            log::error!("Remove exported files: {:?}", e.kind());
        }
    }
}

fn write_cached(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let folder = path.parent().unwrap();
    for dir in [folder.parent().unwrap(), folder] {
        if !directory(dir)? {
            fs::create_dir_all(dir)?;
        }
    }
    let temp = folder.join(uuid::Uuid::new_v4().to_string());
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(bytes);
    drop(file);
    if let Err(e) = result.and_then(|_| fs::rename(&temp, path)) {
        fs::remove_file(temp)?;
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::{memory, test_item};
    use uuid::Uuid;

    #[test]
    fn removes_orphans_and_deleted_files_and_recreates_evicted_files() {
        let mut storage = memory();
        let cache = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let root = cache.join("exports");
        let id = Uuid::new_v4().to_string();
        let orphan = root.join(Uuid::new_v4().to_string());
        fs::create_dir_all(&orphan).unwrap();
        fs::create_dir(root.join(&id)).unwrap();
        storage
            .insert(&test_item(&id, b"hello", 1, false, None), 10)
            .unwrap();
        storage.attach_outputs(cache.clone()).unwrap();
        assert!(!orphan.exists());
        assert!(root.join(&id).exists());
        assert!(storage.output_path(&id, "../file.txt").is_err());
        assert!(storage.output_path("..", "file.txt").is_err());
        let name = "Text 2026-12-17 14.02.txt";
        let file = storage.write_output(&id, name, b"hello").unwrap();
        fs::remove_dir_all(&root).unwrap();
        storage.write_output(&id, name, b"hello").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"hello");
        storage.delete(&id).unwrap();
        assert!(!root.join(id).exists());
        fs::remove_dir_all(cache).unwrap();
    }
}
