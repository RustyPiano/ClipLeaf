use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::Cursor,
    mem::size_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE, SIZE},
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
        },
        Storage::FileSystem::{
            ExtendedFileIdType, FileIdInfo, GetFileInformationByHandleEx,
            GetFinalPathNameByHandleW, OpenFileById, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_ID_INFO, FILE_NAME_NORMALIZED,
            FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
            SIIGBF_THUMBNAILONLY,
        },
    },
};

const IMAGE_SIZE: i32 = 208;

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
}

#[derive(Clone, Debug)]
pub struct TrackedFile {
    path: PathBuf,
    id: Option<FILE_ID_INFO>,
}

impl TrackedFile {
    pub fn new(path: PathBuf) -> Self {
        let id = open(&path).ok().and_then(|file| {
            let mut info = FILE_ID_INFO::default();
            unsafe {
                GetFileInformationByHandleEx(
                    HANDLE(file.as_raw_handle()),
                    FileIdInfo,
                    (&raw mut info).cast(),
                    size_of::<FILE_ID_INFO>() as u32,
                )
            }
            .ok()?;
            Some(info)
        });
        Self { path, id }
    }

    pub fn original(&self) -> &Path {
        &self.path
    }

    pub fn current(&self) -> Option<PathBuf> {
        if self.path.exists() {
            return Some(self.path.clone());
        }
        let drive = open(self.path.ancestors().last()?).ok()?;
        let descriptor = FILE_ID_DESCRIPTOR {
            dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
            Type: ExtendedFileIdType,
            Anonymous: FILE_ID_DESCRIPTOR_0 {
                ExtendedFileId: self.id?.FileId,
            },
        };
        let mut buffer = vec![0u16; 32 * 1024];
        let length = unsafe {
            let file = OpenFileById(
                HANDLE(drive.as_raw_handle()),
                &descriptor,
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                FILE_FLAG_BACKUP_SEMANTICS,
            )
            .ok()?;
            let length = GetFinalPathNameByHandleW(file, &mut buffer, FILE_NAME_NORMALIZED);
            let _ = CloseHandle(file);
            length as usize
        };
        let path = OsString::from_wide(buffer.get(..length)?);
        let path = PathBuf::from(path.to_str()?.strip_prefix(r"\\?\")?);
        let recycled = path
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
        (path.exists() && !recycled).then_some(path)
    }
}

pub struct Picture {
    pub image: image::RgbaImage,
    pub paper: bool,
}

impl Picture {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut png = Cursor::new(Vec::new());
        self.image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(png.into_inner())
    }
}

pub fn blank_page() -> Picture {
    let mut image = image::RgbaImage::from_pixel(160, 196, image::Rgba([255, 255, 255, 235]));
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let line = (24..172).contains(&y) && (y - 24) % 24 < 6;
        if line && (18..142).contains(&x) {
            *pixel = image::Rgba([190, 190, 194, 255]);
        }
    }
    Picture { image, paper: true }
}

fn pixels(bitmap: HBITMAP) -> Option<image::RgbaImage> {
    let mut info = BITMAP::default();
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (width, height, mut bytes) = unsafe {
        if GetObjectW(
            bitmap,
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        ) == 0
        {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        header.bmiHeader.biWidth = width;
        header.bmiHeader.biHeight = -height;
        let mut bytes = vec![0u8; width as usize * height as usize * 4];
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            Some(bytes.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        if lines != height {
            return None;
        }
        (width as u32, height as u32, bytes)
    };
    let opaque = bytes.chunks_exact(4).all(|pixel| pixel[3] == 0);
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        if opaque {
            pixel[3] = 255;
        } else if pixel[3] > 0 {
            let alpha = u32::from(pixel[3]);
            for color in &mut pixel[..3] {
                *color = (u32::from(*color) * 255 / alpha).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(width, height, bytes)
}

pub fn picture(path: &Path) -> Option<Picture> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let size = SIZE {
        cx: IMAGE_SIZE,
        cy: IMAGE_SIZE,
    };
    let load = |factory: &IShellItemImageFactory, kind: SIIGBF| unsafe {
        let bitmap = factory.GetImage(size, kind).ok()?;
        let image = pixels(bitmap);
        let _ = DeleteObject(bitmap);
        image
    };
    let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let read = || {
        let factory: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.ok()?;
        if !path.is_dir() {
            if let Some(image) = load(&factory, SIIGBF_THUMBNAILONLY) {
                return Some(Picture { image, paper: true });
            }
        }
        load(&factory, SIIGBF_ICONONLY).map(|image| Picture {
            image,
            paper: false,
        })
    };
    let picture = read();
    if started {
        unsafe { CoUninitialize() };
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renamed_and_moved_files_are_found() {
        let folder = tempfile::tempdir().unwrap();
        let first = folder.path().join("first.txt");
        std::fs::write(&first, "file").unwrap();
        let file = TrackedFile::new(first.clone());
        assert_eq!(file.current().unwrap(), first);
        let nested = folder.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        let moved = nested.join("second.txt");
        std::fs::rename(&first, &moved).unwrap();
        assert!(same_file::is_same_file(file.current().unwrap(), &moved).unwrap());
        std::fs::remove_file(moved).unwrap();
        assert!(file.current().is_none());
    }

    #[test]
    fn pictures_have_visible_pixels() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("photo.png");
        image::RgbaImage::from_pixel(300, 200, image::Rgba([200, 30, 60, 255]))
            .save(&path)
            .unwrap();
        for path in [path.as_path(), folder.path()] {
            let picture = picture(path).unwrap();
            assert!(picture.image.pixels().any(|pixel| pixel.0[3] > 0));
            assert!(image::load_from_memory(&picture.png().unwrap()).is_ok());
        }
    }
}
