mod layout;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use rusqlite::{functions::FunctionFlags, params, Connection, OpenFlags, OptionalExtension};
use tauri::{AppHandle, Emitter, Manager};

use super::{ClipStorage, ImageTextLine, ImageTextSegment};
use crate::AppState;

#[derive(Debug)]
enum Failure {
    Decode,
    Image(&'static str),
    Service(&'static str),
}

impl From<&'static str> for Failure {
    fn from(reason: &'static str) -> Self {
        Self::Image(reason)
    }
}

pub(crate) struct Queue(pub(crate) Sender<String>);

impl Queue {
    pub(crate) fn attach(&self, storage: &ClipStorage) -> rusqlite::Result<()> {
        let sender = self.0.clone();
        storage.conn.create_scalar_function(
            "queue_image",
            1,
            FunctionFlags::SQLITE_UTF8,
            move |ctx| Ok(sender.send(ctx.get::<String>(0)?).is_ok()),
        )?;
        storage.conn.execute_batch(
            "CREATE TEMP TRIGGER queue_new_image AFTER INSERT ON clips
             WHEN NEW.content_type='image' BEGIN SELECT queue_image(NEW.id); END;
             CREATE TEMP TRIGGER queue_updated_image AFTER UPDATE OF copied_at,content_hash ON clips
             WHEN NEW.content_type='image' AND (OLD.content_hash IS NOT NEW.content_hash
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
    let queue = Queue(sender);
    queue.attach(&app.state::<AppState>().storage.lock().unwrap())?;
    app.manage(queue);
    let app = app.clone();
    std::thread::Builder::new()
        .name("image-text".into())
        .spawn(move || {
            if let Err(reason) = run(&app, receiver) {
                log::error!("Image recognition stopped: {reason}");
            }
        })?;
    Ok(())
}

fn read<T>(
    state: &AppState,
    query: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    let _migration = state.settings_write_lock.lock().unwrap();
    let path = {
        let storage = state.storage.lock().unwrap();
        storage
            .conn
            .path()
            .ok_or_else(|| super::string_to_rusqlite_error("Missing database path".into()))?
            .to_owned()
    };
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    query(&db)
}

fn backlog(db: &Connection) -> rusqlite::Result<VecDeque<String>> {
    let mut stmt = db.prepare(
        "SELECT id FROM clips WHERE content_type='image'
         AND NOT EXISTS (SELECT 1 FROM image_text WHERE clip_id=clips.id)
         ORDER BY COALESCE(copied_at,timestamp) DESC,id DESC",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

fn next_image(
    incoming: &Receiver<String>,
    old: &mut VecDeque<String>,
    delay: Duration,
    mut idle: impl FnMut() -> tauri::Result<bool>,
) -> tauri::Result<Option<String>> {
    while !old.is_empty() {
        match incoming.recv_timeout(delay) {
            Ok(id) => return Ok(Some(id)),
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {
                if idle()? {
                    return Ok(old.pop_front());
                }
            }
        }
    }
    Ok(incoming.recv().ok())
}

struct Image {
    hash: Option<String>,
    item: super::ClipItem,
}

fn load(db: &Connection, id: &str) -> rusqlite::Result<Option<Image>> {
    let columns = super::query::CLIP_COLUMNS;
    db.query_row(
        &format!(
            "SELECT {columns},content_hash FROM clips WHERE id=?1 AND content_type='image'
         AND NOT EXISTS (SELECT 1 FROM image_text WHERE clip_id=?1)"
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

struct Recognition {
    body: String,
    normalized: String,
    lines: String,
}

impl Recognition {
    fn new(lines: &[ImageTextLine]) -> serde_json::Result<Self> {
        let body = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        Ok(Self {
            normalized: crate::search::normalize(&body),
            body,
            lines: serde_json::to_string(lines)?,
        })
    }

    fn save(&self, db: &Connection, id: &str, image: &Image) -> rusqlite::Result<bool> {
        let unhashed = image
            .hash
            .as_deref()
            .is_none_or(str::is_empty)
            .then_some(image.item.content.as_slice());
        let revision = image.item.annotation.as_ref().map(|a| a.revision.as_str());
        let tx = db.unchecked_transaction()?;
        let inserted = tx.execute(
            "INSERT INTO image_text(clip_id,body,lines)
             SELECT id,?3,?4 FROM clips WHERE id=?1 AND content_type='image' AND content_hash IS ?2
             AND (?5 IS NULL OR content=?5)
             AND (SELECT revision FROM annotations WHERE clip_id=?1) IS ?6
             AND NOT EXISTS (SELECT 1 FROM image_text WHERE clip_id=?1)",
            params![id, image.hash, self.body, self.lines, unhashed, revision],
        )?;
        if inserted == 0 {
            return Ok(false);
        }
        if !self.body.is_empty()
            && tx.execute(
                "UPDATE clips_fts SET search_text=?2
             WHERE rowid=(SELECT rowid FROM clips WHERE id=?1) AND clip_id=?1",
                params![id, self.normalized],
            )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.commit()?;
        Ok(true)
    }
}

fn run(app: &AppHandle, incoming: Receiver<String>) -> Result<(), Box<dyn std::error::Error>> {
    platform::background()?;
    let state = app.state::<AppState>();
    let mut old = read(&state, backlog)?;
    let bar = app
        .get_webview_window(crate::window::QUICKBAR_WINDOW_LABEL)
        .ok_or("QuickBar unavailable")?;
    while let Some(id) = next_image(&incoming, &mut old, Duration::from_millis(500), || {
        Ok(!bar.is_visible()?)
    })? {
        let Some(image) = read(&state, |db| load(db, &id))? else {
            continue;
        };
        let lines = match crate::output::png(&image.item)
            .map_err(|_| Failure::Decode)
            .and_then(|bytes| platform::recognize(&bytes))
        {
            Ok(lines) => lines,
            Err(Failure::Decode) => {
                log::warn!("Image recognition skipped an undecodable image");
                Vec::new()
            }
            Err(Failure::Image(reason)) => {
                log::warn!("Image recognition skipped an image: {reason}");
                continue;
            }
            Err(Failure::Service(reason)) => return Err(reason.into()),
        };
        let result = Recognition::new(&lines)?;
        let saved = result.save(&state.storage.lock().unwrap().conn, &id, &image)?;
        if saved && !result.body.is_empty() {
            app.emit("image-text-ready", &id)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
