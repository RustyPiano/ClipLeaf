use super::ClipStorage;
use crate::AppState;
use rusqlite::{functions::FunctionFlags, Connection, OpenFlags, OptionalExtension};
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;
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

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum QrMessage {
    New(String),
    Priority(String),
}

pub(crate) struct QrPriority(Sender<QrMessage>);

impl QrPriority {
    pub(crate) fn request(&self, id: &str) {
        if self.0.send(QrMessage::Priority(id.to_owned())).is_err() {
            log::error!("QR recognition queue closed");
        }
    }
}

pub(crate) struct Queue {
    qr: Option<Sender<QrMessage>>,
    #[cfg(any(target_os = "macos", windows))]
    text: Option<Sender<String>>,
}

impl Queue {
    #[cfg(any(test, not(any(target_os = "macos", windows))))]
    pub(crate) fn qr(sender: Sender<QrMessage>) -> Self {
        Self {
            qr: Some(sender),
            #[cfg(any(target_os = "macos", windows))]
            text: None,
        }
    }

    #[cfg(all(test, any(target_os = "macos", windows)))]
    pub(crate) fn text(sender: Sender<String>) -> Self {
        Self {
            qr: None,
            text: Some(sender),
        }
    }

    pub(crate) fn attach(&self, storage: &ClipStorage) -> rusqlite::Result<()> {
        let qr = self.qr.clone();
        #[cfg(any(target_os = "macos", windows))]
        let text = self.text.clone();
        storage.conn.create_scalar_function(
            "queue_image",
            1,
            FunctionFlags::SQLITE_UTF8,
            move |ctx| {
                let id = ctx.get::<String>(0)?;
                if let Some(sender) = &qr {
                    if sender.send(QrMessage::New(id.clone())).is_err() {
                        log::error!("Image recognition queue closed");
                    }
                }
                #[cfg(any(target_os = "macos", windows))]
                if let Some(sender) = &text {
                    if sender.send(id).is_err() {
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
        )?;
        Ok(())
    }
}

pub(super) fn read<T>(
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

pub(super) fn backlog(db: &Connection, table: &'static str) -> rusqlite::Result<VecDeque<String>> {
    let mut stmt = db.prepare(&format!(
        "SELECT id FROM clips WHERE content_type='image'
         AND NOT EXISTS (SELECT 1 FROM {table} WHERE clip_id=clips.id)
         ORDER BY COALESCE(copied_at,timestamp) DESC,id DESC",
    ))?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

#[cfg(any(target_os = "macos", windows))]
pub(super) fn next_image(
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

fn next_qr(
    incoming: &Receiver<QrMessage>,
    priority: &mut VecDeque<String>,
    fresh: &mut VecDeque<String>,
    old: &mut VecDeque<String>,
    delay: Duration,
    mut idle: impl FnMut() -> tauri::Result<bool>,
) -> tauri::Result<Option<String>> {
    loop {
        loop {
            match incoming.try_recv() {
                Ok(QrMessage::Priority(id)) => priority.push_front(id),
                Ok(QrMessage::New(id)) => fresh.push_back(id),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(None),
            }
        }
        if let Some(id) = priority.pop_front() {
            return Ok(Some(id));
        }
        if let Some(id) = fresh.pop_front() {
            return Ok(Some(id));
        }
        if old.is_empty() {
            match incoming.recv() {
                Ok(QrMessage::Priority(id)) => priority.push_front(id),
                Ok(QrMessage::New(id)) => fresh.push_back(id),
                Err(_) => return Ok(None),
            }
        } else {
            match incoming.recv_timeout(delay) {
                Ok(QrMessage::Priority(id)) => priority.push_front(id),
                Ok(QrMessage::New(id)) => fresh.push_back(id),
                Err(RecvTimeoutError::Timeout) => {
                    if idle()? {
                        return Ok(old.pop_front());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }
}

pub(crate) fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let (qr_sender, qr_receiver) = mpsc::channel();
    #[cfg(any(target_os = "macos", windows))]
    let queue = Queue {
        qr: Some(qr_sender.clone()),
        text: Some(super::ocr::start(app)?),
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let queue = Queue::qr(qr_sender.clone());
    queue.attach(&app.state::<AppState>().storage.lock().unwrap())?;
    app.manage(queue);
    app.manage(QrPriority(qr_sender));
    let app = app.clone();
    std::thread::Builder::new()
        .name("image-qr".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let run = || -> Result<(), Box<dyn std::error::Error>> {
                let mut old = read(&state, |db| backlog(db, "image_qr"))?;
                let bar = app
                    .get_webview_window(crate::window::QUICKBAR_WINDOW_LABEL)
                    .ok_or("QuickBar unavailable")?;
                let mut priority = VecDeque::new();
                let mut fresh = VecDeque::new();
                while let Some(id) = next_qr(
                    &qr_receiver,
                    &mut priority,
                    &mut fresh,
                    &mut old,
                    Duration::from_millis(500),
                    || Ok(!bar.is_visible()?),
                )? {
                    match ClipStorage::scan_qr(&state.storage, &id, true) {
                        Ok(false) => continue,
                        Ok(true) => {}
                        Err(reason) => {
                            log::error!("QR recognition failed: {reason}");
                            continue;
                        }
                    }
                    if let Err(error) = app.emit("image-qr-ready", &id) {
                        log::error!("QR notification failed: {error}");
                    }
                }
                Ok(())
            };
            if let Err(reason) = run() {
                log::error!("QR recognition stopped: {reason}");
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::{memory, test_item};
    use crate::storage::ContentType;

    #[test]
    fn previewed_and_new_images_precede_backfill() {
        let storage = memory();
        for (id, time) in [("older", 1), ("newer", 2)] {
            let mut item = test_item(id, id.as_bytes(), time, false, None);
            item.content_type = ContentType::Image;
            storage.insert(&item, 100).unwrap();
        }
        let (sender, receiver) = mpsc::channel();
        let priority = QrPriority(sender.clone());
        Queue::qr(sender).attach(&storage).unwrap();
        let mut old = backlog(&storage.conn, "image_qr").unwrap();
        let mut item = test_item("incoming", b"incoming", 0, false, None);
        item.content_type = ContentType::Image;
        storage.insert(&item, 100).unwrap();
        priority.request("previewed");
        let mut previewed = VecDeque::new();
        let mut fresh = VecDeque::new();
        for expected in ["previewed", "incoming", "newer", "older"] {
            let id = next_qr(
                &receiver,
                &mut previewed,
                &mut fresh,
                &mut old,
                Duration::ZERO,
                || Ok(true),
            )
            .unwrap();
            assert_eq!(id.as_deref(), Some(expected));
        }
    }

    #[test]
    fn queue_reattaches_to_another_database() {
        let first = memory();
        let second = memory();
        let (qr_sender, qr_receiver) = mpsc::channel();
        #[cfg(any(target_os = "macos", windows))]
        let (text_sender, text_receiver) = mpsc::channel();
        #[cfg(any(target_os = "macos", windows))]
        let queue = Queue {
            qr: Some(qr_sender),
            text: Some(text_sender),
        };
        #[cfg(not(any(target_os = "macos", windows)))]
        let queue = Queue::qr(qr_sender);
        queue.attach(&first).unwrap();
        queue.attach(&second).unwrap();
        let mut item = test_item("migrated", b"image", 1, false, None);
        item.content_type = ContentType::Image;
        second.insert(&item, 10).unwrap();
        assert_eq!(
            qr_receiver.try_recv().unwrap(),
            QrMessage::New("migrated".into())
        );
        #[cfg(any(target_os = "macos", windows))]
        assert_eq!(text_receiver.try_recv().unwrap(), "migrated");
    }
}
