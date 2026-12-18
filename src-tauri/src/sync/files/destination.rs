use super::{Entry, Failure, Result};
use crate::storage::{
    hash_bytes,
    received::{directory, Target},
};
use rusqlite::{params, Connection};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};
use uuid::Uuid;

#[cfg(unix)]
fn available(path: &Path) -> io::Result<u64> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = std::mem::MaybeUninit::uninit();
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let stat = unsafe { stat.assume_init() };
    u64::try_from(u128::from(stat.f_bavail) * u128::from(stat.f_frsize)).map_err(io::Error::other)
}

#[cfg(windows)]
fn available(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None) }
        .map_err(io::Error::other)?;
    Ok(free)
}

fn component(s: &str) -> Result<()> {
    if matches!(s, "" | "." | "..") || s.contains(['/', '\\', '\0']) {
        return Err(Failure::Interrupted);
    }
    Ok(())
}

fn local_name(s: &str) -> String {
    if !cfg!(windows) {
        return s.into();
    }
    let mut name = s
        .trim_end_matches([' ', '.'])
        .replace(|c: char| c.is_control() || "<>:\"|?*".contains(c), "_");
    let base = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    if name.is_empty()
        || matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(*p)
                .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
        })
    {
        name.insert(0, '_');
    }
    name
}

pub(crate) fn filenames(filename: &str, directory: bool) -> impl Iterator<Item = String> {
    let name = local_name(filename);
    let ext = if directory {
        None
    } else {
        Path::new(&name).extension().and_then(|s| s.to_str())
    };
    let ext = ext.filter(|s| s.len() < 240);
    let split = name.len() - ext.map_or(0, |e| e.len() + 1);
    (1usize..).map(move |n| {
        let (stem, extension) = name.split_at(split);
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let keep = 255usize.saturating_sub(suffix.len() + extension.len());
        format!(
            "{}{}{}",
            &stem[..stem.floor_char_boundary(keep)],
            suffix,
            extension
        )
    })
}

fn reserve(parent: &Path, entry: &Entry) -> Result<PathBuf> {
    for name in filenames(&entry.name, entry.directory) {
        let path = parent.join(name);
        let result = if entry.directory && entry.target.is_none() {
            fs::create_dir(&path)
        } else {
            File::create_new(&path).map(drop)
        };
        match result {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || path.try_exists()? => continue,
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!()
}

pub(super) fn set_time(path: &Path, nanos: i64) -> io::Result<()> {
    let duration = Duration::from_nanos(nanos.unsigned_abs());
    let time = if nanos < 0 {
        UNIX_EPOCH.checked_sub(duration)
    } else {
        UNIX_EPOCH.checked_add(duration)
    }
    .ok_or(io::ErrorKind::InvalidData)?;
    set_modified(path, time)
}

#[cfg(unix)]
pub(crate) fn set_modified(path: &Path, time: std::time::SystemTime) -> io::Result<()> {
    File::open(path)?.set_modified(time)
}

#[cfg(windows)]
pub(crate) fn set_modified(path: &Path, time: std::time::SystemTime) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
    OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)?
        .set_modified(time)
}

pub(super) fn discard_ready(target: &Target) -> Result<()> {
    let folder = target.root.join(&target.id);
    if directory(&folder)? {
        discard(&folder)?;
    }
    Ok(())
}

fn discard(path: &Path) -> io::Result<()> {
    let dest = path.with_file_name(format!("{}.discard", Uuid::new_v4()));
    fs::rename(path, &dest)?;
    crate::storage::received::remove_later(vec![dest]);
    Ok(())
}

fn key(root: usize, parts: &[String]) -> Result<String> {
    Ok(serde_json::to_string(&(root, parts))?)
}

fn blob(entry: &Entry) -> Result<String> {
    Ok(hash_bytes(&serde_json::to_vec(&(
        entry.root,
        &entry.relative,
        entry.bytes,
        entry.modified,
    ))?))
}

pub(super) struct Plan {
    part: PathBuf,
    db: Connection,
    pub total: u64,
    pub received: u64,
    pub count: usize,
}

pub(super) fn prepare(target: &Target) -> Result<()> {
    let part = target.root.join(format!("{}.part", target.id));
    for path in [&target.root, &part] {
        if !directory(path)? {
            fs::create_dir_all(path)?;
            if !directory(path)? {
                return Err(Failure::Interrupted);
            }
        }
    }
    Ok(())
}

impl Plan {
    pub fn new(target: &Target) -> Result<Self> {
        let part = target.root.join(format!("{}.part", target.id));
        let db = Connection::open("")?;
        db.execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY,source TEXT UNIQUE,entry TEXT,blob TEXT UNIQUE,directory INTEGER,local TEXT); BEGIN")?;
        Ok(Self {
            db,
            part,
            total: 0,
            received: 0,
            count: 0,
        })
    }

    pub fn add(&mut self, entry: Entry) -> Result<()> {
        component(&entry.name)?;
        for part in entry.relative.iter().chain(entry.target.iter().flatten()) {
            component(part)?
        }
        if entry.index != self.count
            || entry.relative.last().is_some_and(|s| s != &entry.name)
            || (entry.target.is_some() && (entry.relative.is_empty() || cfg!(windows)))
        {
            return Err(Failure::Interrupted);
        }
        let mut slot = None;
        if !entry.directory && entry.target.is_none() {
            let hash = blob(&entry)?;
            let path = self.part.join(&hash);
            match path.symlink_metadata() {
                Ok(m) if m.is_file() && m.len() <= entry.bytes => {
                    self.received = self.received.checked_add(m.len()).ok_or(Failure::Space)?
                }
                Ok(_) => return Err(Failure::Interrupted),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            slot = Some(hash);
        }
        self.total = self.total.checked_add(entry.size()).ok_or(Failure::Space)?;
        self.db.execute(
            "INSERT INTO items VALUES(?1,?2,?3,?4,?5,NULL)",
            params![
                entry.index,
                key(entry.root, &entry.relative)?,
                serde_json::to_string(&entry)?,
                slot,
                entry.directory && entry.target.is_none()
            ],
        )?;
        self.count += 1;
        Ok(())
    }

    pub fn check_space(&self) -> Result<()> {
        for item in self.part.read_dir()? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| Failure::Interrupted)?;
            if !self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM items WHERE blob=?1)",
                [name],
                |r| r.get::<_, bool>(0),
            )? {
                if item.file_type()?.is_dir() {
                    fs::remove_dir_all(item.path())?
                } else {
                    fs::remove_file(item.path())?
                }
            }
        }
        if self.total - self.received > available(&self.part)? {
            return Err(Failure::Space);
        }
        Ok(())
    }

    pub fn item(&self, id: usize) -> Result<Entry> {
        let value: String =
            self.db
                .query_row("SELECT entry FROM items WHERE id=?1", [id], |r| r.get(0))?;
        Ok(serde_json::from_str(&value)?)
    }

    pub fn restart(&self, item: &Entry) -> Result<()> {
        fs::remove_file(self.part.join(blob(item)?))?;
        Ok(())
    }

    pub fn open(&self, item: &Entry) -> Result<File> {
        let path = self.part.join(blob(item)?);
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        Ok(options.open(path)?)
    }

    fn local(&self, root: usize, parts: &[String], directory: bool) -> Result<PathBuf> {
        let path: String = self.db.query_row(
            "SELECT local FROM items WHERE source=?1 AND (directory=1 OR NOT ?2)",
            params![key(root, parts)?, directory],
            |r| r.get(0),
        )?;
        Ok(path.into())
    }

    pub fn assemble(&self) -> Result<Vec<String>> {
        let blobs = self
            .part
            .with_file_name(format!("{}.discard", Uuid::new_v4()));
        fs::rename(&self.part, &blobs)?;
        fs::create_dir(&self.part)?;
        let mut names = vec![];
        for idx in 0..self.count {
            let entry = self.item(idx)?;
            let parent = match entry.relative.split_last() {
                None => self.part.clone(),
                Some((_, parts)) => self.local(entry.root, parts, true)?,
            };
            let local = reserve(&parent, &entry)?;
            if entry.relative.is_empty() {
                names.push(
                    local
                        .file_name()
                        .unwrap()
                        .to_str()
                        .ok_or(Failure::Interrupted)?
                        .to_owned(),
                );
            }
            if !entry.directory && entry.target.is_none() {
                fs::rename(blobs.join(blob(&entry)?), &local)?;
                #[cfg(unix)]
                if entry.execute != 0 {
                    use std::os::unix::fs::PermissionsExt;
                    let mut mode = local.metadata()?.permissions();
                    mode.set_mode(mode.mode() | (entry.execute & 0o111));
                    fs::set_permissions(&local, mode)?;
                }
            }
            self.db.execute(
                "UPDATE items SET local=?1 WHERE id=?2",
                params![local.to_str().ok_or(Failure::Interrupted)?, idx],
            )?;
        }
        fs::remove_dir(blobs)?;
        for idx in (0..self.count).rev() {
            let entry = self.item(idx)?;
            let path = self.local(entry.root, &entry.relative, false)?;
            #[cfg(unix)]
            if let Some(target) = entry.target {
                let root = self.local(entry.root, &[], true)?;
                let dest = self.local(entry.root, &target, false)?;
                let mut relative = PathBuf::new();
                for _ in 1..entry.relative.len() {
                    relative.push("..")
                }
                relative.push(dest.strip_prefix(root).map_err(|_| Failure::Interrupted)?);
                if relative.as_os_str().is_empty() {
                    relative.push(".")
                }
                fs::remove_file(&path)?;
                std::os::unix::fs::symlink(relative, path)?;
                continue;
            }
            set_time(&path, entry.modified)?;
        }
        Ok(names)
    }

    pub fn publish(&self, target: &Target) -> Result<()> {
        fs::rename(&self.part, target.root.join(&target.id))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escaping_names_and_link_components() {
        for bad in [
            "",
            ".",
            "..",
            "/abs",
            "../escape",
            "nested/file",
            "C:\\windows",
            "\\\\host\\file",
            "x\0y",
        ] {
            assert_eq!(component(bad), Err(Failure::Interrupted));
        }
        assert!(component("报告 (2).pdf").is_ok());
        #[cfg(windows)]
        {
            for name in [".gitignore", ".env", ".vscode", ".CON"] {
                assert_eq!(local_name(name), name);
            }
            assert_eq!(local_name("...  "), "_");
            assert_eq!(local_name("LPT1.log"), "_LPT1.log");
            assert_eq!(local_name("CON.txt"), "_CON.txt");
            assert_eq!(local_name("a?b. "), "a_b");
        }
    }
}
