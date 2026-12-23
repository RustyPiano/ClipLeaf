use crate::AppState;
use std::path::{Component, Path};
use tauri::State;

#[cfg(target_os = "macos")]
fn thumbnail(path: &Path) -> Option<String> {
    use objc2_core_foundation::{
        CFBoolean, CFDictionary, CFMutableData, CFNumber, CFString, CFType, CFURL,
    };
    use objc2_image_io::{
        kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
        kCGImageSourceThumbnailMaxPixelSize, CGImageDestination, CGImageSource,
    };
    let url = CFURL::from_file_path(path)?;
    let data = CFMutableData::new(None, 0)?;
    let limit = CFNumber::new_i32(960);
    let png = CFString::from_static_str("public.png");
    unsafe {
        let source = CGImageSource::with_url(&url, None)?;
        let keys: [&CFString; 3] = [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ];
        let values: [&CFType; 3] = [
            CFBoolean::new(true).as_ref(),
            CFBoolean::new(true).as_ref(),
            limit.as_ref(),
        ];
        let options = CFDictionary::from_slices(&keys, &values);
        let image = source.thumbnail_at_index(0, Some(options.as_opaque()))?;
        let dest = CGImageDestination::with_data(&data, &png, 1, None)?;
        dest.add_image(&image, None);
        if !dest.finalize() {
            return None;
        }
    }
    Some(crate::storage::png_data_url(&data.to_vec()))
}

#[cfg(not(target_os = "macos"))]
fn thumbnail(path: &Path) -> Option<String> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut thumb = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .thumbnail(960, 960);
    thumb.apply_orientation(orientation);
    Some(crate::storage::png_data_url(
        &crate::clipboard::encode_png(&thumb).ok()?,
    ))
}

#[derive(Default, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileInfo {
    pub directory: bool,
    pub missing: bool,
    pub bytes: Option<u64>,
    pub thumbnail: Option<String>,
}

#[tauri::command]
pub async fn file_info(
    state: State<'_, AppState>,
    id: String,
    preview: bool,
) -> Result<Vec<FileInfo>, String> {
    let paths = crate::commands::with_reader(&state, move |storage| {
        let item = storage
            .get_by_id(&id)
            .map_err(|e| e.to_string())?
            .ok_or("Clip not found")?;
        if item.content_type != crate::storage::ContentType::Files {
            return Err("Expected files".into());
        }
        Ok(crate::storage::split_file_paths(
            std::str::from_utf8(&item.content).map_err(|e| e.to_string())?,
        ))
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || inspect(&paths, preview))
        .await
        .map_err(|e| e.to_string())?
}

fn local_files() -> Result<impl Fn(&Path) -> bool, String> {
    let local = local_paths().map_err(|error| error.to_string())?;
    Ok(move |path: &Path| {
        path.is_absolute()
            && !path.as_os_str().as_encoded_bytes().starts_with(b"//")
            && !path.components().any(|part| part == Component::ParentDir)
            && local(path)
    })
}

fn inspect(paths: &[String], preview: bool) -> Result<Vec<FileInfo>, String> {
    let local = local_files()?;
    paths
        .iter()
        .map(|value| {
            let path = Path::new(value);
            if !local(path) {
                return Ok(FileInfo::default());
            }
            let meta = match std::fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(FileInfo {
                        missing: true,
                        ..FileInfo::default()
                    });
                }
                Err(error) => return Err(error.to_string()),
            };
            let thumbnail = if preview
                && paths.len() == 1
                && meta.is_file()
                && crate::photos::is_photo(value)
            {
                thumbnail(path)
            } else {
                None
            };
            Ok(FileInfo {
                directory: meta.is_dir(),
                missing: false,
                bytes: meta.is_file().then_some(meta.len()),
                thumbnail,
            })
        })
        .collect()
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
        let files = inspect(&paths, false).unwrap();
        assert_eq!(
            files.iter().map(|file| file.missing).collect::<Vec<_>>(),
            [false, false, false, false, true]
        );
        assert!(files[3].directory);
    }
}
