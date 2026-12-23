use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Listener};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::storage::{ClipItem, ClipStorage, CopyMarker};

type Targets = BTreeMap<String, String>;

#[derive(Default)]
pub(crate) struct Captures {
    generation: AtomicU64,
    cleared: AtomicU64,
    pending: Mutex<BTreeMap<u64, Targets>>,
}

impl Captures {
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn cleared(&self, generation: u64) -> bool {
        generation < self.cleared.load(Ordering::SeqCst)
    }

    pub fn begin(&self, storage: &ClipStorage) -> rusqlite::Result<u64> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let targets = storage.removal_targets(None)?;
        self.pending
            .lock()
            .unwrap()
            .insert(generation, targets.into_iter().collect());
        Ok(generation)
    }

    pub fn insert(
        &self,
        storage: &ClipStorage,
        generation: u64,
        item: &ClipItem,
        limit: usize,
    ) -> rusqlite::Result<(Option<String>, Vec<String>)> {
        if generation == self.generation() {
            return storage.insert(item, limit);
        }
        let marker = CopyMarker::from_payload(item.content_type.clone(), &item.content);
        let before = match storage.matches_history(&marker, false)? {
            Some(id) => storage.removal_targets(Some(&[id]))?.pop(),
            None => None,
        };
        let result = storage.insert(item, limit)?;
        let id = result.0.as_ref().unwrap_or(&item.id);
        if let Some((_, version)) = storage
            .removal_targets(Some(std::slice::from_ref(id)))?
            .pop()
        {
            let mut pending = self.pending.lock().unwrap();
            for (_, targets) in pending.range_mut(generation + 1..) {
                if result.0.is_none()
                    || before
                        .as_ref()
                        .is_some_and(|(old_id, old)| old_id == id && targets.get(id) == Some(old))
                {
                    targets.insert(id.clone(), version.clone());
                }
            }
        }
        Ok(result)
    }

    pub fn cancel(&self, generation: u64) {
        self.pending.lock().unwrap().remove(&generation);
    }

    pub fn clear(
        &self,
        storage: &ClipStorage,
        generation: u64,
    ) -> rusqlite::Result<(Vec<String>, bool)> {
        let targets = self
            .pending
            .lock()
            .unwrap()
            .remove(&generation)
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>();
        let result = storage.clear_unchanged(&targets)?;
        self.cleared.fetch_max(generation, Ordering::SeqCst);
        Ok(result)
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum TimerEvent {
    Pause,
    Resume,
    Undo,
}

pub(crate) struct UndoWindow {
    app: AppHandle,
    listener: tauri::EventId,
    events: mpsc::UnboundedReceiver<TimerEvent>,
}

impl UndoWindow {
    pub fn new(app: &AppHandle, token: Uuid) -> Self {
        let (send, events) = mpsc::unbounded_channel();
        let listener =
            app.listen(
                format!("removal-{token}"),
                move |event| match serde_json::from_str(event.payload()) {
                    Ok(action) => {
                        let _ = send.send(action);
                    }
                    Err(error) => log::error!("Invalid removal event: {error}"),
                },
            );
        Self {
            app: app.clone(),
            listener,
            events,
        }
    }

    pub async fn expired(mut self) -> bool {
        let mut paused = false;
        loop {
            let event = if paused {
                self.events.recv().await
            } else {
                match tokio::time::timeout(Duration::from_secs(8), self.events.recv()).await {
                    Ok(event) => event,
                    Err(_) => return true,
                }
            };
            match event {
                Some(TimerEvent::Pause) => paused = true,
                Some(TimerEvent::Resume) => paused = false,
                Some(TimerEvent::Undo) | None => return false,
            }
        }
    }
}

impl Drop for UndoWindow {
    fn drop(&mut self) {
        self.app.unlisten(self.listener);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::{memory, test_item};

    #[test]
    fn late_duplicates_only_replace_unmodified_targets() {
        let db = memory();
        let captures = Captures::default();
        for id in ["unchanged", "edited"] {
            db.insert(&test_item(id, id.as_bytes(), 1, false, None), 10)
                .unwrap();
        }
        let generation = captures.generation();
        let clear = captures.begin(&db).unwrap();
        db.set_clip_label("edited", Some("keep".into())).unwrap();
        for id in ["unchanged", "edited"] {
            captures
                .insert(
                    &db,
                    generation,
                    &test_item("duplicate", id.as_bytes(), 2, false, None),
                    10,
                )
                .unwrap();
        }
        assert_eq!(captures.clear(&db, clear).unwrap().0, ["unchanged"]);
        assert!(db.get_by_id("edited").unwrap().is_some());
    }

    #[test]
    fn clear_uses_the_capture_boundary_even_if_encoding_finishes_later() {
        let db = memory();
        let captures = Captures::default();
        let before = captures.generation();
        let clear = captures.begin(&db).unwrap();
        let after = captures.generation();
        for (id, generation) in [("before", before), ("after", after)] {
            captures
                .insert(
                    &db,
                    generation,
                    &test_item(id, id.as_bytes(), 1, false, None),
                    10,
                )
                .unwrap();
        }
        assert_eq!(captures.clear(&db, clear).unwrap().0, ["before"]);
        assert!(captures.cleared(before));
        assert!(!captures.cleared(after));
        let cancelled = captures.begin(&db).unwrap();
        captures.cancel(cancelled);
        assert!(!captures.cleared(after));
        assert!(db.get_by_id("after").unwrap().is_some());
    }
}
