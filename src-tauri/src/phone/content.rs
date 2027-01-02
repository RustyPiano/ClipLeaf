use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use anyhow::{ensure, Context, Result};
use image::{metadata::Orientation, ImageDecoder};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tempfile::NamedTempFile;
use uuid::Uuid;

use crate::{
    clipboard::{encode_png, image_thumbnail},
    storage::{self, ClipItem, ClipStorage, ContentType, FrontendClipItem},
    AppState,
};

pub const MAX_FILE: u64 = 1024 * 1024 * 1024;
pub const MAX_TEXT: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    File,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub mime: String,
    pub size: u64,
}

impl Header {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.is_empty() && self.id.len() <= 64,
            "Invalid transfer ID"
        );
        ensure!(
            self.size
                <= if self.kind == Kind::Text {
                    MAX_TEXT
                } else {
                    MAX_FILE
                },
            "Too large"
        );
        if self.kind != Kind::Text {
            ensure!(
                !matches!(self.name.as_str(), "" | "." | "..")
                    && !self.name.contains(['/', '\\', '\0']),
                "Invalid name"
            );
        }
        Ok(())
    }
}

pub enum Source {
    Bytes(Vec<u8>),
    File(PathBuf, SystemTime),
}

pub struct Outgoing {
    pub header: Header,
    pub source: Source,
}

impl Outgoing {
    fn new(kind: Kind, name: String, mime: &str, size: u64, source: Source) -> Result<Self> {
        let header = Header {
            id: Uuid::new_v4().to_string(),
            kind,
            name,
            mime: mime.into(),
            size,
        };
        header.validate()?;
        Ok(Self { header, source })
    }

    fn text(bytes: Vec<u8>) -> Result<Self> {
        std::str::from_utf8(&bytes)?;
        Self::new(
            Kind::Text,
            String::new(),
            "text/plain",
            bytes.len() as u64,
            Source::Bytes(bytes),
        )
    }
}

fn files(paths: Vec<String>) -> Result<Vec<Outgoing>> {
    let mut result = Vec::new();
    for path in paths {
        let path = PathBuf::from(path);
        let info = path.metadata()?;
        if info.is_dir() {
            continue;
        }
        ensure!(info.is_file(), "Unsupported file");
        let name = path
            .file_name()
            .context("Missing filename")?
            .to_string_lossy()
            .into_owned();
        result.push(Outgoing::new(
            Kind::File,
            name,
            "application/octet-stream",
            info.len(),
            Source::File(path, info.modified()?),
        )?);
    }
    Ok(result)
}

#[cfg(any(target_os = "macos", windows))]
pub(super) fn pocket_outgoing(paths: Vec<String>, texts: Vec<String>) -> Result<Vec<Outgoing>> {
    let mut items = files(paths)?;
    for text in texts {
        items.push(Outgoing::text(text.into_bytes())?);
    }
    ensure!(!items.is_empty(), "No files");
    Ok(items)
}

pub fn outgoing(item: ClipItem, output: &crate::photos::FileOutput) -> Result<Vec<Outgoing>> {
    match item.content_type {
        ContentType::Text => Ok(vec![Outgoing::text(item.content)?]),
        ContentType::Image => {
            let png = crate::output::png(&item)
                .map_err(anyhow::Error::msg)?
                .into_owned();
            Ok(vec![Outgoing::new(
                Kind::Image,
                "ClipLeaf.png".into(),
                "image/png",
                png.len() as u64,
                Source::Bytes(png),
            )?])
        }
        ContentType::Files => {
            let paths =
                crate::paste::selected_files(output, &[item], None).map_err(anyhow::Error::msg)?;
            let items = files(paths)?;
            ensure!(!items.is_empty(), "No files");
            Ok(items)
        }
    }
}

fn download(mut file: NamedTempFile, name: &str) -> Result<(String, fs::File)> {
    let directory = file
        .path()
        .parent()
        .context("Missing downloads")?
        .to_owned();
    for candidate in crate::sync::files::filenames(name, false) {
        let path = directory
            .join(candidate)
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid downloads path"))?;
        match file.persist_noclobber(&path) {
            Ok(created) => return Ok((path, created)),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    unreachable!()
}

pub(super) fn remove_download(path: &str, created: fs::File) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if metadata.is_file()
        && same_file::Handle::from_file(created)? == same_file::Handle::from_path(path)?
    {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn photo(path: &Path) -> Result<Option<ClipItem>> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let format = reader.format();
    let decoded = reader.into_decoder().and_then(|mut decoder| {
        let mut limits = image::Limits::default();
        limits.reserve(decoder.total_bytes())?;
        decoder.set_limits(limits)?;
        let orientation = decoder.orientation()?;
        Ok((image::DynamicImage::from_decoder(decoder)?, orientation))
    });
    match decoded {
        Ok((mut decoded, orientation)) => {
            decoded.apply_orientation(orientation);
            let png = if format == Some(image::ImageFormat::Png)
                && orientation == Orientation::NoTransforms
            {
                fs::read(path)?
            } else {
                encode_png(&decoded).map_err(anyhow::Error::msg)?
            };
            let thumbnail = image_thumbnail(&decoded, &png).map_err(anyhow::Error::msg)?;
            let mut clip = item(ContentType::Image, png);
            clip.thumbnail = Some(thumbnail);
            Ok(Some(clip))
        }
        Err(image::ImageError::IoError(e)) if e.kind() != io::ErrorKind::UnexpectedEof => {
            Err(e.into())
        }
        Err(_) => Ok(None),
    }
}

pub fn item(kind: ContentType, content: Vec<u8>) -> ClipItem {
    let timestamp = storage::current_timestamp();
    ClipItem {
        id: Uuid::new_v4().to_string(),
        timestamp,
        copied_at: Some(timestamp),
        content_type: kind,
        content,
        local_only: Some(false),
        thumbnail: None,
        annotation: None,
        is_pinned: false,
        pin_order: None,
        label: None,
        html: None,
        source_url: None,
        source_app: None,
        original_text: None,
    }
}

pub struct History {
    pub db: Arc<Mutex<ClipStorage>>,
    pub app: Option<AppHandle>,
    pub downloads: Option<PathBuf>,
}

pub enum Incoming {
    Text(Vec<u8>),
    Binary(NamedTempFile),
}

impl Incoming {
    pub fn byte_count(&self) -> io::Result<u64> {
        match self {
            Self::Text(data) => Ok(data.len() as u64),
            Self::Binary(file) => Ok(file.as_file().metadata()?.len()),
        }
    }
}

impl History {
    pub fn temporary(&self, kind: Kind) -> Result<Incoming> {
        if kind == Kind::Text {
            return Ok(Incoming::Text(Vec::new()));
        }
        let dir = self.downloads.as_ref().context("Missing downloads")?;
        fs::create_dir_all(dir)?;
        Ok(Incoming::Binary(NamedTempFile::new_in(dir)?))
    }

    pub fn receive(&self, header: &Header, body: Incoming, phone: &str) -> Result<String> {
        header.validate()?;
        ensure!(body.byte_count()? == header.size, "Incomplete transfer");
        match body {
            Incoming::Text(data) => {
                let private = crate::secrets::detect_secret(std::str::from_utf8(&data)?).is_some();
                let mut clip = item(ContentType::Text, data);
                clip.local_only = Some(private);
                self.save(clip, phone)
            }
            Incoming::Binary(file) => {
                if header.kind == Kind::Image {
                    if let Some(image) = photo(file.path())? {
                        let id = self.save(image, phone)?;
                        #[cfg(any(target_os = "macos", windows))]
                        self.notify_pocket(phone, &id, &header.name, None);
                        return Ok(id);
                    }
                }
                let (path, created) = download(file, &header.name)?;
                let paths = storage::encode_file_paths(std::slice::from_ref(&path));
                let result = self.save(item(ContentType::Files, paths.into_bytes()), phone);
                if let Err(error) = &result {
                    remove_download(&path, created).with_context(|| {
                        format!("History write failed ({error}), download cleanup failed")
                    })?;
                }
                #[cfg(any(target_os = "macos", windows))]
                if let Ok(id) = &result {
                    self.notify_pocket(phone, id, &header.name, Some(path));
                }
                result
            }
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    fn notify_pocket(&self, phone: &str, id: &str, name: &str, path: Option<String>) {
        let Some(app) = self.app.clone() else { return };
        let settings = app.state::<AppState>().settings.get();
        if !settings.pocket || !settings.pocket_phone {
            return;
        }
        let db = self.db.clone();
        let phone = phone.to_owned();
        let id = id.to_owned();
        let name = name.to_owned();
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(path) = path {
                crate::pocket::receive(&app, &phone, &path, false);
            } else {
                match pocket_image(&db, &id, &name) {
                    Ok(path) => crate::pocket::receive(&app, &phone, &path, true),
                    Err(_) => log::warn!("Pocket image export failed"),
                }
            }
        });
    }

    fn save(&self, received: ClipItem, phone: &str) -> Result<String> {
        let limit = self.app.as_ref().map_or(5000, |a| {
            a.state::<AppState>().settings.get().max_history_items
        });
        let (id, removed, preview) = {
            let db = self.db.lock().unwrap();
            let (id, removed) = db.insert_from_phone(&received, phone, limit)?;
            let preview = db.get_preview_by_id(&id);
            (id, removed, preview)
        };
        if let Some(app) = &self.app {
            crate::clipboard::emit_history_trimmed(app, removed);
            match preview {
                Ok(Some(item)) => {
                    if let Err(e) =
                        app.emit("clipboard-changed", FrontendClipItem::from_preview(item))
                    {
                        log::error!("Phone history: {e}");
                    }
                }
                Ok(None) => log::debug!("Received clip outside history limit"),
                Err(e) => log::error!("Phone history preview: {e}"),
            }
            crate::tray::update_tray_menu(app);
        }
        Ok(id)
    }
}

#[cfg(any(target_os = "macos", windows))]
pub(super) fn pocket_image(
    db: &Mutex<ClipStorage>,
    id: &str,
    name: &str,
) -> Result<String, String> {
    let image = crate::output::source(db, id)?;
    let name = Path::new(name).with_extension("png");
    let path =
        crate::output::generate_file(db, &image, name.to_str().ok_or("Invalid image name")?)?;
    path.into_os_string()
        .into_string()
        .map_err(|_| "Invalid cache path".into())
}

#[test]
fn photo_rotates_jpeg_and_thumbnail_with_exif_orientation_6() {
    use image::{codecs::jpeg::JpegEncoder, GenericImageView, ImageEncoder};

    let file = NamedTempFile::new().unwrap();
    let mut encoder = JpegEncoder::new(file.as_file());
    let mut exif = b"MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
    encoder.set_exif_metadata(exif).unwrap();
    let source = image::RgbImage::from_fn(512, 256, |x, _| {
        image::Rgb([if x < 256 { 0 } else { 255 }; 3])
    });
    encoder.encode_image(&source).unwrap();

    let clip = photo(file.path()).unwrap().unwrap();
    let full = image::load_from_memory(&clip.content).unwrap();
    let thumbnail = image::load_from_memory(&clip.thumbnail.unwrap()).unwrap();
    assert_eq!(full.dimensions(), (256, 512));
    assert_eq!(thumbnail.dimensions(), (128, 256));
    for image in [full, thumbnail] {
        assert!(image.get_pixel(0, 0)[0] < image.get_pixel(0, image.height() - 1)[0]);
    }
}
