use crate::storage::ClipStorage;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const TAKEN: &str = ".taken";

pub fn inside(path: &Path, folder: &Path) -> bool {
    if path.starts_with(folder) {
        return true;
    }
    match (fs::canonicalize(path), fs::canonicalize(folder)) {
        (Ok(path), Ok(folder)) => path.starts_with(folder),
        _ => false,
    }
}

fn folders(root: &Path, group: &str) -> Vec<PathBuf> {
    let folder = root.join("pocket").join(group);
    if !folder.exists() {
        return Vec::new();
    }
    match fs::read_dir(folder) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(error) => {
            log::warn!("Pocket cleanup: {error}");
            Vec::new()
        }
    }
}

fn recent(folder: &Path, now: SystemTime) -> bool {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    std::iter::once(folder.to_path_buf())
        .chain(files.map(|entry| entry.path()))
        .filter_map(|path| path.symlink_metadata().ok()?.modified().ok())
        .any(|time| now.duration_since(time).map_or(true, |age| age < KEPT))
}

pub fn remove(folders: Vec<PathBuf>) {
    for folder in folders {
        if let Err(error) = fs::remove_dir_all(folder) {
            log::warn!("Pocket cleanup: {error}");
        }
    }
}

pub fn finished_items(root: &Path, now: SystemTime) -> Vec<PathBuf> {
    folders(root, "items")
        .into_iter()
        .filter(|folder| !folder.join(TAKEN).exists() || !recent(folder, now))
        .collect()
}

pub fn expired_copies(root: &Path, now: SystemTime) -> Vec<PathBuf> {
    folders(root, "copied")
        .into_iter()
        .filter(|folder| !recent(folder, now))
        .collect()
}

pub fn unused_copies(copies: Vec<PathBuf>, storage: &ClipStorage) -> Vec<PathBuf> {
    copies
        .into_iter()
        .filter(|folder| {
            let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
                return false;
            };
            storage.mentions_file(name).map_or_else(
                |error| {
                    log::warn!("Pocket cleanup: {error}");
                    false
                },
                |used| !used,
            )
        })
        .collect()
}

#[cfg(windows)]
#[derive(Debug)]
pub struct Stored(PathBuf);

#[cfg(windows)]
impl Stored {
    pub fn new(file: &Path) -> Option<Self> {
        file.parent().map(|folder| Self(folder.to_path_buf()))
    }
}

#[cfg(windows)]
impl Drop for Stored {
    fn drop(&mut self) {
        let folder = std::mem::take(&mut self.0);
        std::thread::spawn(move || {
            if folder.exists() && !folder.join(TAKEN).exists() {
                remove(vec![folder]);
            }
        });
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn mark_taken(root: &Path, files: &[PathBuf]) {
    let items = root.join("pocket").join("items");
    for file in files {
        let Some(folder) = file.parent() else {
            continue;
        };
        if !file.exists() || !folder.parent().is_some_and(|parent| inside(parent, &items)) {
            continue;
        }
        if let Err(error) = fs::write(folder.join(TAKEN), []) {
            log::warn!("Keep Pocket file: {error}");
        }
    }
}

pub fn written_text(root: &Path, paths: &[String], limit: usize) -> Option<String> {
    let copied = root.join("pocket").join("copied");
    let texts: Vec<String> = paths
        .iter()
        .map(Path::new)
        .filter(|path| path.extension().is_some_and(|kind| kind == "txt"))
        .filter(|path| inside(path, &copied))
        .filter(|path| path.metadata().is_ok_and(|file| file.len() <= limit as u64))
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{
        encode_file_paths,
        test_support::{memory, test_item},
        ContentType,
    };

    fn folder(root: &Path, group: &str) -> PathBuf {
        let folder = root
            .join("pocket")
            .join(group)
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "x").unwrap();
        folder
    }

    #[test]
    fn dragged_out_files_stay_a_week_and_others_leave_at_once() {
        let root = tempfile::tempdir().unwrap();
        let unused = folder(root.path(), "items");
        let taken = folder(root.path(), "items");
        mark_taken(root.path(), &[taken.join("a.txt"), "/elsewhere/b".into()]);
        let now = SystemTime::now();
        remove(finished_items(root.path(), now));
        assert!(!unused.exists() && taken.exists());

        let later = now + KEPT * 2;
        assert_eq!(finished_items(root.path(), later).len(), 1);
        let file = fs::File::options()
            .write(true)
            .open(taken.join("a.txt"))
            .unwrap();
        file.set_modified(later - KEPT / 2).unwrap();
        assert!(finished_items(root.path(), later).is_empty());
    }

    #[test]
    fn old_copies_stay_while_history_uses_them() {
        let root = tempfile::tempdir().unwrap();
        let used = folder(root.path(), "copied");
        let unused = folder(root.path(), "copied");
        let storage = memory();
        let path = used.join("a.txt").to_str().unwrap().to_owned();
        let mut item = test_item("a", encode_file_paths(&[path]).as_bytes(), 1, true, None);
        item.content_type = ContentType::Files;
        storage.insert(&item, 10).unwrap();
        let now = SystemTime::now();
        assert!(expired_copies(root.path(), now).is_empty());
        let expired = expired_copies(root.path(), now + KEPT * 2);
        assert_eq!(expired.len(), 2);
        remove(unused_copies(expired, &storage));
        assert!(used.exists() && !unused.exists());
    }

    #[test]
    fn only_text_written_by_pocket_is_read_back() {
        let root = tempfile::tempdir().unwrap();
        let copied = folder(root.path(), "copied").join("a.txt");
        let other = root.path().join("b.txt");
        fs::write(&other, "other").unwrap();
        let paths = [copied, other].map(|path| path.to_str().unwrap().to_owned());
        assert_eq!(written_text(root.path(), &paths, 10).as_deref(), Some("x"));
        assert_eq!(written_text(root.path(), &paths[1..], 10), None);
        assert_eq!(written_text(root.path(), &paths, 0), None);
    }
}
