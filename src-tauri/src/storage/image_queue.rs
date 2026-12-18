use super::ClipStorage;
use crate::AppState;
use rusqlite::{functions::FunctionFlags, Connection, OptionalExtension};
use std::sync::mpsc::{self, Sender};
use tauri::{AppHandle, Emitter, Manager};

pub(super) struct Image {
    pub hash: Option<String>,
    pub item: super::ClipItem,
}

impl Image {
    pub fn unhashed_content(&self) -> Option<&[u8]> {
        self.hash
            .as_deref()
            .is_none_or(str::is_empty)
            .then_some(self.item.content.as_slice())
    }

    pub fn revision(&self) -> Option<&str> {
        self.item.annotation.as_ref().map(|a| a.revision.as_str())
    }

    pub fn load(db: &Connection, id: &str, table: &'static str) -> rusqlite::Result<Option<Image>> {
        let columns = super::query::CLIP_COLUMNS;
        db.query_row(
            &format!(
                "SELECT {columns},content_hash FROM clips WHERE id=?1 AND content_type='image'
         AND NOT EXISTS (SELECT 1 FROM {table} WHERE clip_id=?1)"
            ),
            [id],
            |row| {
                let mut item = ClipStorage::raw_item(row)?;
                item.annotation = super::annotations::Annotation::load(db, id)?;
                Ok(Image {
                    hash: row.get("content_hash")?,
                    item,
                })
            },
        )
        .optional()
    }
}

pub(crate) struct Queue(pub(crate) Vec<Sender<String>>);

impl Queue {
    pub(crate) fn attach(&self, storage: &ClipStorage) -> rusqlite::Result<()> {
        let senders = self.0.clone();
        storage.conn.create_scalar_function(
            "queue_image",
            1,
            FunctionFlags::SQLITE_UTF8,
            move |ctx| {
                let id = ctx.get::<String>(0)?;
                for sender in &senders {
                    if sender.send(id.clone()).is_err() {
                        log::error!("Image recognition queue closed");
                    }
                }
                Ok(true)
            },
        )?;
        storage.conn.execute_batch(
            "CREATE TEMP TRIGGER queue_new_image AFTER INSERT ON clips
             WHEN NEW.content_type='image' BEGIN SELECT queue_image(NEW.id); END;
             CREATE TEMP TRIGGER queue_updated_image AFTER UPDATE OF copied_at,content_hash ON clips
             WHEN NEW.content_type='image' AND (OLD.content_hash IS NOT NEW.content_hash
                  OR NOT EXISTS (SELECT 1 FROM image_qr WHERE clip_id=NEW.id)
                  OR NOT EXISTS (SELECT 1 FROM image_text WHERE clip_id=NEW.id))
             BEGIN SELECT queue_image(NEW.id); END;
             CREATE TEMP TRIGGER queue_annotation AFTER INSERT ON annotations
             BEGIN SELECT queue_image(NEW.clip_id); END;
             CREATE TEMP TRIGGER queue_original AFTER DELETE ON annotations
             WHEN EXISTS (SELECT 1 FROM clips WHERE id=OLD.clip_id AND content_type='image')
             BEGIN SELECT queue_image(OLD.clip_id); END;",
        )
    }
}

pub(crate) fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let (sender, receiver) = mpsc::channel();
    let queue = Queue(vec![
        sender,
        #[cfg(any(target_os = "macos", windows))]
        super::ocr::start(app)?,
    ]);
    queue.attach(&app.state::<AppState>().storage.lock().unwrap())?;
    app.manage(queue);
    let app = app.clone();
    std::thread::Builder::new()
        .name("image-qr".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            for id in receiver {
                match ClipStorage::scan_qr(&state.storage, &id, true) {
                    Ok(false) => continue,
                    Ok(true) => {}
                    Err(reason) => log::error!("QR recognition failed: {reason}"),
                }
                if let Err(error) = app.emit("image-qr-ready", &id) {
                    log::error!("QR notification failed: {error}");
                }
            }
        })?;
    Ok(())
}
