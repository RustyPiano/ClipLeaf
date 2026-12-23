use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use anyhow::{ensure, Context, Result};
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

pub fn outgoing(item: ClipItem, strip_location_in: Option<&Path>) -> Result<Vec<Outgoing>> {
    let mut result = vec![];
    let mut add = |kind, name: String, mime: &str, size, source| -> Result<()> {
        let header = Header {
            id: Uuid::new_v4().to_string(),
            kind,
            name,
            mime: mime.into(),
            size,
        };
        header.validate()?;
        result.push(Outgoing { header, source });
        Ok(())
    };
    match item.content_type {
        ContentType::Text => {
            std::str::from_utf8(&item.content)?;
            add(
                Kind::Text,
                String::new(),
                "text/plain",
                item.content.len() as u64,
                Source::Bytes(item.content),
            )?;
        }
        ContentType::Image => {
            let png = crate::output::png(&item)
                .map_err(anyhow::Error::msg)?
                .into_owned();
            add(
                Kind::Image,
                "ClipLeaf.png".into(),
                "image/png",
                png.len() as u64,
                Source::Bytes(png),
            )?;
        }
        ContentType::Files => {
            let paths = storage::split_file_paths(std::str::from_utf8(&item.content)?);
            let paths = match strip_location_in {
                Some(dir) => crate::photos::copies_without_location(&paths, dir)
                    .map_err(anyhow::Error::msg)?,
                None => paths,
            };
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
                add(
                    Kind::File,
                    name,
                    "application/octet-stream",
                    info.len(),
                    Source::File(path, info.modified()?),
                )?;
            }
        }
    }
    ensure!(!result.is_empty(), "No files");
    Ok(result)
}

fn download(mut file: NamedTempFile, name: &str) -> Result<PathBuf> {
    let directory = file
        .path()
        .parent()
        .context("Missing downloads")?
        .to_owned();
    for candidate in crate::sync::files::filenames(name, false) {
        let path = directory.join(candidate);
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    unreachable!()
}

fn photo(path: &Path) -> Result<Option<ClipItem>> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let format = reader.format();
    match reader.decode() {
        Ok(decoded) => {
            let png = if format == Some(image::ImageFormat::Png) {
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
        let received = match body {
            Incoming::Text(data) => {
                let private = crate::secrets::detect_secret(std::str::from_utf8(&data)?).is_some();
                let mut clip = item(ContentType::Text, data);
                clip.local_only = Some(private);
                clip
            }
            Incoming::Binary(file) => {
                if header.kind == Kind::Image {
                    if let Some(image) = photo(file.path())? {
                        return self.save(image, phone);
                    }
                }
                let path = download(file, &header.name)?;
                let paths = storage::encode_file_paths(&[path
                    .to_str()
                    .context("Invalid downloads path")?
                    .into()]);
                item(ContentType::Files, paths.into_bytes())
            }
        };
        self.save(received, phone)
    }

    fn save(&self, received: ClipItem, phone: &str) -> Result<String> {
        let limit = self.app.as_ref().map_or(5000, |a| {
            a.state::<AppState>().settings.get().max_history_items
        });
        let (id, removed, preview) = {
            let db = self.db.lock().unwrap();
            let (id, removed) = db.insert_from_phone(&received, phone, limit)?;
            let preview = db
                .get_preview_by_id(&id)?
                .context("Missing received clip")?;
            (id, removed, preview)
        };
        if let Some(app) = &self.app {
            crate::clipboard::emit_history_trimmed(app, removed);
            if let Err(e) = app.emit("clipboard-changed", FrontendClipItem::from_preview(preview)) {
                log::error!("Phone history: {e}");
            }
            crate::tray::update_tray_menu(app);
        }
        Ok(id)
    }
}
