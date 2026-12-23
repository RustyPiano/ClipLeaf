use std::path::{Component, Path};

pub(crate) fn local_files() -> Result<impl Fn(&Path) -> bool, String> {
    let local = local_paths().map_err(|error| error.to_string())?;
    Ok(move |path: &Path| {
        path.is_absolute()
            && !path.as_os_str().as_encoded_bytes().starts_with(b"//")
            && !path.components().any(|part| part == Component::ParentDir)
            && local(path)
    })
}

pub fn missing_indices(paths: &[String]) -> Result<Vec<usize>, String> {
    let local = local_files()?;
    let mut missing = Vec::new();
    for (index, value) in paths.iter().enumerate() {
        let path = Path::new(value);
        if !local(path) {
            continue;
        }
        match std::fs::symlink_metadata(path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing.push(index),
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(missing)
}

#[cfg(windows)]
fn local_paths() -> std::io::Result<impl Fn(&Path) -> bool> {
    use std::path::Prefix;
    use windows::{
        core::PCWSTR,
        Win32::{
            Storage::FileSystem::GetDriveTypeW,
            System::WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
        },
    };
    Ok(|path: &Path| {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let Prefix::Disk(drive) = prefix.kind() else {
            return false;
        };
        let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
        matches!(
            unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) },
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK
        )
    })
}

#[cfg(unix)]
fn local_paths() -> std::io::Result<impl Fn(&Path) -> bool> {
    let remote = remote_mounts()?;
    Ok(move |path: &Path| !remote.iter().any(|mount| path.starts_with(mount)))
}

#[cfg(target_os = "macos")]
fn remote_mounts() -> std::io::Result<Vec<std::path::PathBuf>> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf};
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut entries = vec![unsafe { std::mem::zeroed::<libc::statfs>() }; count as usize + 1];
    let read = unsafe {
        libc::getfsstat(
            entries.as_mut_ptr(),
            std::mem::size_of_val(entries.as_slice()) as i32,
            libc::MNT_NOWAIT,
        )
    };
    if read < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut mounts = vec![PathBuf::from("/Network"), PathBuf::from("/net")];
    for fs in entries.iter().take(read as usize) {
        if fs.f_flags & libc::MNT_LOCAL as u32 == 0 {
            let bytes = unsafe { std::ffi::CStr::from_ptr(fs.f_mntonname.as_ptr()) }.to_bytes();
            mounts.push(PathBuf::from(OsStr::from_bytes(bytes)));
        }
    }
    Ok(mounts)
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn remote_mounts() -> std::io::Result<Vec<std::path::PathBuf>> {
    use std::{
        ffi::{CStr, OsStr},
        os::unix::ffi::OsStrExt,
        path::PathBuf,
    };
    let file = unsafe { libc::setmntent(c"/proc/self/mounts".as_ptr(), c"r".as_ptr()) };
    if file.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let mut mounts = Vec::new();
    let mut entry = std::mem::MaybeUninit::<libc::mntent>::uninit();
    let mut buf = vec![0; 65536];
    loop {
        let next = unsafe {
            libc::getmntent_r(file, entry.as_mut_ptr(), buf.as_mut_ptr(), buf.len() as i32)
        };
        if next.is_null() {
            break;
        }
        let kind = unsafe { CStr::from_ptr((*next).mnt_type) }.to_bytes();
        if matches!(
            kind,
            b"nfs" | b"nfs4" | b"cifs" | b"smb3" | b"autofs" | b"9p" | b"ceph" | b"davfs" | b"afs"
        ) || kind.starts_with(b"fuse.")
        {
            let dir = unsafe { CStr::from_ptr((*next).mnt_dir) }.to_bytes();
            mounts.push(PathBuf::from(OsStr::from_bytes(dir)));
        }
    }
    unsafe {
        libc::endmntent(file);
    }
    Ok(mounts)
}

#[cfg(all(
    unix,
    not(target_os = "macos"),
    not(all(target_os = "linux", target_env = "gnu"))
))]
fn remote_mounts() -> std::io::Result<Vec<std::path::PathBuf>> {
    Ok(["/mnt", "/media", "/net", "/run/user"]
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_network_and_relative_paths_but_reports_a_missing_local_file() {
        let root = std::env::temp_dir();
        let paths = vec![
            "//server/share/report".to_string(),
            r"\\server\share\report".to_string(),
            "relative".to_string(),
            root.to_string_lossy().into_owned(),
            root.join(uuid::Uuid::new_v4().to_string())
                .to_string_lossy()
                .into_owned(),
        ];
        assert_eq!(missing_indices(&paths).unwrap(), vec![4]);
    }
}
