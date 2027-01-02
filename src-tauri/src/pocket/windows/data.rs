use image::ImageDecoder;
use std::{
    ffi::{c_void, OsString},
    fs::{self, File},
    io::Write,
    mem::{size_of, ManuallyDrop},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::LazyLock,
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY,
        System::{
            Com::{
                CoTaskMemFree, IDataObject, IStream, DVASPECT_CONTENT, FORMATETC, STGMEDIUM,
                STGMEDIUM_0, TYMED_HGLOBAL, TYMED_ISTREAM,
            },
            DataExchange::RegisterClipboardFormatW,
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{ReleaseStgMedium, CF_DIB, CF_HDROP, CF_UNICODETEXT},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, DragQueryFileW, ILFree, IShellItemArray,
            SHCreateDataObject, SHCreateShellItemArrayFromDataObject,
            SHCreateShellItemArrayFromIDLists, SHParseDisplayName, FD_ATTRIBUTES, FILEDESCRIPTORW,
            HDROP, SIGDN_FILESYSPATH,
        },
    },
};

const BITMAP_FILE_HEADER: usize = 14;

struct Formats {
    descriptor: u16,
    contents: u16,
    html: u16,
    rtf: u16,
    link: u16,
    png: u16,
}

static FORMATS: LazyLock<Formats> = LazyLock::new(|| {
    let register = |name| unsafe { RegisterClipboardFormatW(name) } as u16;
    Formats {
        descriptor: register(w!("FileGroupDescriptorW")),
        contents: register(w!("FileContents")),
        html: register(w!("HTML Format")),
        rtf: register(w!("Rich Text Format")),
        link: register(w!("UniformResourceLocatorW")),
        png: register(w!("PNG")),
    }
});

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub plain: String,
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
    pub link: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    File(PathBuf),
    Received(PathBuf),
    Text(Text),
}

#[derive(Debug, Default)]
pub struct Received {
    pub items: Vec<Incoming>,
    pub failed: usize,
}

impl Received {
    fn collect(results: impl Iterator<Item = Result<Incoming, String>>) -> Self {
        let mut received = Self::default();
        for result in results {
            match result {
                Ok(item) => received.items.push(item),
                Err(error) => {
                    log::warn!("Pocket item: {error}");
                    received.failed += 1;
                }
            }
        }
        received
    }
}

fn receive(
    folder: Result<PathBuf, String>,
    write: impl FnOnce(&Path) -> Result<PathBuf, String>,
) -> Result<Incoming, String> {
    let folder = folder?;
    write(&folder).map(Incoming::Received).inspect_err(|_| {
        if let Err(error) = fs::remove_dir_all(&folder) {
            log::warn!("Pocket cleanup: {error}");
        }
    })
}

fn format(id: u16, index: i32, medium: i32) -> FORMATETC {
    FORMATETC {
        cfFormat: id,
        ptd: null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: index,
        tymed: medium as u32,
    }
}

fn offers(data: &IDataObject, id: u16) -> bool {
    let medium = TYMED_HGLOBAL.0 | TYMED_ISTREAM.0;
    unsafe { data.QueryGetData(&format(id, -1, medium)) }.is_ok()
}

pub fn accepts(data: &IDataObject) -> bool {
    [
        CF_HDROP.0,
        FORMATS.descriptor,
        CF_UNICODETEXT.0,
        FORMATS.link,
        FORMATS.png,
        CF_DIB.0,
    ]
    .into_iter()
    .any(|id| offers(data, id))
}

struct Medium(STGMEDIUM);

impl Drop for Medium {
    fn drop(&mut self) {
        unsafe { ReleaseStgMedium(&mut self.0) }
    }
}

fn global_bytes(memory: HGLOBAL) -> Vec<u8> {
    unsafe {
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        bytes
    }
}

fn bytes(data: &IDataObject, id: u16) -> Option<Vec<u8>> {
    let medium = Medium(unsafe { data.GetData(&format(id, -1, TYMED_HGLOBAL.0)) }.ok()?);
    Some(global_bytes(unsafe { medium.0.u.hGlobal })).filter(|bytes| !bytes.is_empty())
}

fn wide(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn terminated(mut bytes: Vec<u8>) -> Vec<u8> {
    if let Some(end) = bytes.iter().position(|byte| *byte == 0) {
        bytes.truncate(end);
    }
    bytes
}

fn paths(data: &IDataObject) -> Vec<PathBuf> {
    let list = format(CF_HDROP.0, -1, TYMED_HGLOBAL.0);
    if let Ok(medium) = unsafe { data.GetData(&list) }.map(Medium) {
        let drop = HDROP(unsafe { medium.0.u.hGlobal.0 });
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        return (0..count)
            .map(|index| {
                let length = unsafe { DragQueryFileW(drop, index, None) } as usize;
                let mut path = vec![0; length + 1];
                unsafe { DragQueryFileW(drop, index, Some(&mut path)) };
                OsString::from_wide(&path[..length]).into()
            })
            .collect();
    }
    let read = || -> windows::core::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        unsafe {
            let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(data)?;
            for index in 0..items.GetCount()? {
                let Ok(name) = items.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH) else {
                    continue;
                };
                found.push(OsString::from_wide(name.as_wide()).into());
                CoTaskMemFree(Some(name.0 as *const c_void));
            }
        }
        Ok(found)
    };
    read().unwrap_or_default()
}

fn save_stream(stream: &IStream, file: &mut File) -> Result<(), String> {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0;
        unsafe {
            stream.Read(
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                Some(&mut read),
            )
        }
        .ok()
        .map_err(|e| e.to_string())?;
        if read == 0 {
            return Ok(());
        }
        file.write_all(&buffer[..read as usize])
            .map_err(|e| e.to_string())?;
    }
}

fn safe_name(name: &str) -> String {
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_end_matches([' ', '.']);
    if name.is_empty() {
        "file".into()
    } else {
        name.into()
    }
}

fn virtual_files(data: &IDataObject) -> Vec<(i32, String, u64)> {
    let Some(group) = bytes(data, FORMATS.descriptor) else {
        return Vec::new();
    };
    let Some(count) = group.first_chunk::<4>().map(|raw| u32::from_le_bytes(*raw)) else {
        return Vec::new();
    };
    let size = size_of::<FILEDESCRIPTORW>();
    group[4..]
        .chunks_exact(size)
        .take(count as usize)
        .enumerate()
        .filter_map(|(index, raw)| {
            let entry = unsafe { raw.as_ptr().cast::<FILEDESCRIPTORW>().read_unaligned() };
            let (flags, attributes) = (entry.dwFlags, entry.dwFileAttributes);
            if flags & FD_ATTRIBUTES.0 as u32 != 0 && attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                return None;
            }
            let name = entry.cFileName;
            let end = name
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(name.len());
            let bytes = u64::from(entry.nFileSizeHigh) << 32 | u64::from(entry.nFileSizeLow);
            Some((
                index as i32,
                safe_name(&String::from_utf16_lossy(&name[..end])),
                bytes,
            ))
        })
        .collect()
}

fn save_virtual(
    data: &IDataObject,
    (index, name, size): &(i32, String, u64),
    folder: &Path,
) -> Result<PathBuf, String> {
    let wanted = format(FORMATS.contents, *index, TYMED_ISTREAM.0 | TYMED_HGLOBAL.0);
    let medium = Medium(unsafe { data.GetData(&wanted) }.map_err(|e| e.to_string())?);
    let path = folder.join(name);
    let mut file = File::create_new(&path).map_err(|e| e.to_string())?;
    if medium.0.tymed == TYMED_ISTREAM.0 as u32 {
        let stream = unsafe { &*medium.0.u.pstm };
        let stream = stream.as_ref().ok_or("Missing file stream")?;
        save_stream(stream, &mut file)?;
    } else {
        let mut bytes = global_bytes(unsafe { medium.0.u.hGlobal });
        if *size > 0 {
            bytes.truncate(usize::try_from(*size).unwrap_or(usize::MAX));
        }
        file.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_all(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

pub fn clone_into(path: &Path, folder: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().ok_or("Missing filename")?;
    let copy = folder.join(name);
    copy_all(path, &copy).map_err(|e| e.to_string())?;
    Ok(copy)
}

fn image_bytes(data: &IDataObject) -> Option<Vec<u8>> {
    if let Some(png) = bytes(data, FORMATS.png) {
        return Some(png);
    }
    let bitmap = bytes(data, CF_DIB.0)?;
    let decoder =
        image::codecs::bmp::BmpDecoder::new_without_file_header(std::io::Cursor::new(bitmap))
            .ok()?;
    let image = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

pub fn read(
    data: &IDataObject,
    image_name: &str,
    temporary: impl Fn(&Path) -> bool,
    folder: impl Fn() -> Result<PathBuf, String>,
) -> Received {
    let files = paths(data);
    if !files.is_empty() {
        return Received::collect(files.into_iter().map(|path| {
            if temporary(&path) {
                return receive(folder(), |folder| clone_into(&path, folder));
            }
            Ok(Incoming::File(path))
        }));
    }
    let link = bytes(data, FORMATS.link)
        .map(|bytes| wide(&bytes))
        .filter(|link| !link.is_empty());
    let promised = virtual_files(data);
    let shortcut = |name: &str| name.to_lowercase().ends_with(".url");
    let only_link = link.is_some() && promised.iter().all(|(_, name, _)| shortcut(name));
    if !promised.is_empty() && !only_link {
        return Received::collect(
            promised
                .iter()
                .map(|entry| receive(folder(), |folder| save_virtual(data, entry, folder))),
        );
    }
    let plain = bytes(data, CF_UNICODETEXT.0)
        .map(|bytes| wide(&bytes))
        .filter(|text| !text.is_empty());
    if plain.is_some() || link.is_some() {
        let text = Incoming::Text(Text {
            plain: plain.or_else(|| link.clone()).unwrap_or_default(),
            html: bytes(data, FORMATS.html).map(terminated),
            rtf: bytes(data, FORMATS.rtf).map(terminated),
            link,
        });
        return Received::collect(std::iter::once(Ok(text)));
    }
    Received::collect(image_bytes(data).into_iter().map(|png| {
        receive(folder(), |folder| {
            let path = folder.join(image_name);
            fs::write(&path, png).map_err(|e| e.to_string())?;
            Ok(path)
        })
    }))
}

struct IdList(*mut ITEMIDLIST);

impl Drop for IdList {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}

pub fn files_object(paths: &[PathBuf]) -> Result<IDataObject, String> {
    let lists = paths
        .iter()
        .map(|path| {
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let mut list = null_mut();
            unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut list, 0, None) }
                .map_err(|e| e.to_string())?;
            Ok(IdList(list))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let raw: Vec<*const ITEMIDLIST> = lists.iter().map(|list| list.0.cast_const()).collect();
    unsafe {
        SHCreateShellItemArrayFromIDLists(&raw)
            .and_then(|items| items.BindToHandler(None, &BHID_DataObject))
    }
    .map_err(|e| e.to_string())
}

fn put(data: &IDataObject, id: u16, bytes: &[u8]) -> windows::core::Result<()> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let target = GlobalLock(memory).cast::<u8>();
        target.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        let _ = GlobalUnlock(memory);
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: memory },
            pUnkForRelease: ManuallyDrop::new(None),
        };
        let result = data.SetData(&format(id, -1, TYMED_HGLOBAL.0), &medium, true);
        if result.is_err() {
            let _ = GlobalFree(memory);
        }
        result
    }
}

pub fn text_object(text: &Text) -> Result<IDataObject, String> {
    let wide = |value: &str| -> Vec<u8> {
        value
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    let build = || -> windows::core::Result<IDataObject> {
        let data: IDataObject = unsafe { SHCreateDataObject(None, None, None) }?;
        put(&data, CF_UNICODETEXT.0, &wide(&text.plain))?;
        if let Some(link) = &text.link {
            put(&data, FORMATS.link, &wide(link))?;
        }
        for (id, value) in [(FORMATS.html, &text.html), (FORMATS.rtf, &text.rtf)] {
            if let Some(value) = value {
                put(&data, id, &[value.as_slice(), &[0]].concat())?;
            }
        }
        Ok(data)
    };
    build().map_err(|e| e.to_string())
}

pub fn image_object(path: &Path) -> Result<IDataObject, String> {
    let mut decoder = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    picture.apply_orientation(orientation);
    let picture = picture.to_rgba8();
    let mut page =
        image::RgbaImage::from_pixel(picture.width(), picture.height(), image::Rgba([255; 4]));
    image::imageops::overlay(&mut page, &picture, 0, 0);
    let encode = |image: image::DynamicImage, format| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, format)
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(bytes.into_inner())
    };
    let flat = image::DynamicImage::ImageRgba8(page).to_rgb8();
    let bitmap = encode(flat.into(), image::ImageFormat::Bmp)?;
    let png = encode(picture.into(), image::ImageFormat::Png)?;
    let build = || -> windows::core::Result<IDataObject> {
        let data: IDataObject = unsafe { SHCreateDataObject(None, None, None) }?;
        put(&data, FORMATS.png, &png)?;
        put(&data, CF_DIB.0, &bitmap[BITMAP_FILE_HEADER..])?;
        Ok(data)
    };
    build().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::OleInitialize;

    #[test]
    fn dragged_text_keeps_its_formats() {
        unsafe { OleInitialize(None) }.unwrap();
        let text = Text {
            plain: "口袋 Pocket".into(),
            html: Some(b"Version:0.9".to_vec()),
            rtf: Some(b"{\\rtf1}".to_vec()),
            link: Some("https://example.org/a".into()),
        };
        let data = text_object(&text).unwrap();
        assert!(accepts(&data));
        let read = read(&data, "Image.png", |_| false, || Err("unused".into()));
        assert_eq!(read.items, [Incoming::Text(text)]);
    }

    #[test]
    fn dragged_files_keep_their_paths() {
        unsafe { OleInitialize(None) }.unwrap();
        let folder = tempfile::tempdir().unwrap();
        let copies = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = ["one.txt", "两个.txt"]
            .iter()
            .map(|name| folder.path().join(name))
            .collect();
        for path in &paths {
            fs::write(path, "file").unwrap();
        }
        let data = files_object(&paths).unwrap();
        let kept = read(&data, "Image.png", |_| false, || Err("unused".into())).items;
        assert_eq!(kept.len(), paths.len());
        for (item, path) in kept.iter().zip(&paths) {
            let Incoming::File(kept) = item else {
                panic!("{item:?}")
            };
            assert!(same_file::is_same_file(kept, path).unwrap());
        }
        let received = read(&data, "Image.png", |_| true, || Ok(copies.path().into()));
        let names: Vec<_> = received
            .items
            .iter()
            .map(|item| match item {
                Incoming::Received(path) => path.file_name().unwrap().to_str().unwrap(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(names, ["one.txt", "两个.txt"]);
        assert_eq!(fs::read_dir(copies.path()).unwrap().count(), 2);
    }

    #[test]
    fn one_failed_file_does_not_lose_the_others() {
        unsafe { OleInitialize(None) }.unwrap();
        let folder = tempfile::tempdir().unwrap();
        let copies = tempfile::tempdir().unwrap();
        let paths = ["one.txt", "two.txt"].map(|name| folder.path().join(name));
        for path in &paths {
            fs::write(path, "file").unwrap();
        }
        fs::write(copies.path().join("one.txt"), "taken").unwrap();
        fs::create_dir(copies.path().join("two.txt")).unwrap();
        let data = files_object(&paths).unwrap();
        let received = read(&data, "Image.png", |_| true, || Ok(copies.path().into()));
        assert_eq!(received.failed, 1);
        assert_eq!(
            received.items,
            [Incoming::Received(copies.path().join("one.txt"))]
        );
    }

    #[test]
    fn promised_names_cannot_leave_the_folder() {
        assert_eq!(safe_name(r"..\\..\\a:b.png"), "a_b.png");
        assert_eq!(safe_name("folder/图.png"), "图.png");
        assert_eq!(safe_name(".. "), "file");
    }
}
