pub mod clipboard;
mod engine;
pub(crate) mod files;
mod frame;
pub(crate) mod machine;
mod net;
mod pacing;
mod pairing;
pub(crate) use pairing::phone_relays;
pub mod ranges;
mod transfer;
mod types;
pub mod wire;

use crate::{
    storage::{ClipItem, ClipStorage},
    AppState,
};
use clipboard::{Conditions, Time, Tracker};
use engine::{Command, Engine, Host, Reply};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, oneshot};
use types::{Finished, PairingCode, SyncDevice, SyncStatus};

struct Desktop {
    app: AppHandle,
    tracker: Arc<Tracker>,
}

impl Host for Desktop {
    fn usage(&self, metric: crate::usage::Metric) {
        crate::usage::record(&self.app, metric);
    }

    fn settings(&self) -> crate::settings::Settings {
        self.app.state::<AppState>().settings.get()
    }

    fn status(&self, status: SyncStatus) {
        if let Err(e) = self.app.emit("sync-status", status) {
            log::error!("Sync status: {e}");
        }
    }

    fn progress(&self, id: &str, received: u64, total: u64) {
        if let Err(e) = self.app.emit(
            "remote-files-progress",
            serde_json::json!({"id":id,"received":received,"total":total}),
        ) {
            log::error!("Remote files progress: {e}");
        }
    }

    fn paired(&self, result: Finished) {
        if let Err(e) = self.app.emit("pairing-finished", result) {
            log::error!("Pairing result: {e}");
        }
    }

    fn refresh(&self, added: usize, removed: Vec<String>) {
        if added > 0 {
            crate::usage::received(&self.app, added);
        }
        let app = self.app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = app.emit(
                "clips-used",
                serde_json::json!({"changed":added,"removed":removed}),
            ) {
                log::error!("Sync history refresh: {e}");
            }
            crate::tray::update_tray_menu(&app);
        });
    }

    fn sequence(&self) -> Option<u64> {
        if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        crate::paste::clipboard_sequence()
    }

    fn tracker(&self) -> &Tracker {
        &self.tracker
    }

    fn install(&self, item: &ClipItem, job: &engine::Install) -> Result<bool, String> {
        let state = self.app.state::<AppState>();
        let question = job.question;
        if self.sequence() != Some(question.sequence) || self.settings().capture_paused {
            return Ok(false);
        }
        let prepared = crate::paste::PreparedClip::new(item)?;
        let safe = match self.tracker.known(question.sequence) {
            Some(Some(id)) => state
                .storage
                .lock()
                .unwrap()
                .get_preview_by_id(&id)
                .map_err(|e| e.to_string())?
                .is_some(),
            known => crate::clipboard::current_in_history(&state, known.is_some())?,
        };
        if job.live.is_none()
            && state
                .storage
                .lock()
                .unwrap()
                .copied_id(&job.key, &job.peer.device, job.seq)
                .map_err(|e| e.to_string())?
                .as_ref()
                != Some(&item.id)
        {
            return Ok(false);
        }
        let locked = machine::locked()?;
        let Ok(_guard) = state.clipboard_use_lock.try_lock() else {
            return Ok(false);
        };
        let settings = self.settings();
        let conditions = Conditions {
            origin: (job.peer.device.clone(), job.seq),
            connected: job.peer.is_current() && job.link.current(),
            enabled: job.enabled.strong_count() > 0,
            paused: settings.capture_paused,
            pasting: state.sequence.active(),
            locked,
            safe,
            sequence: self.sequence(),
        };
        self.tracker
            .install(item, question, job.age, job.answered, conditions, || {
                prepared.write(
                    &state.last_copied_by_us,
                    settings.takes_plain_text(),
                    || {
                        if !job.peer.is_current()
                            || !job.link.current()
                            || job.enabled.strong_count() == 0
                            || state.sequence.active()
                            || state.settings.get().capture_paused
                            || self.sequence() != Some(question.sequence)
                            || question
                                .time
                                .elapsed(Time::now())
                                .saturating_add(std::time::Duration::from_millis(job.age.max))
                                > std::time::Duration::from_secs(10)
                        {
                            return Err("Clipboard conditions changed".into());
                        }
                        Ok(())
                    },
                )?;
                Ok(state
                    .last_copied_by_us
                    .lock()
                    .unwrap()
                    .as_ref()
                    .and_then(crate::paste::CopyWrite::sequence))
            })
    }
}

#[derive(Default)]
pub struct Service {
    pub tracker: Arc<Tracker>,
    commands: Mutex<Option<mpsc::UnboundedSender<Command>>>,
    migration: tokio::sync::Mutex<()>,
}

impl Service {
    fn start(
        &self,
        app: &AppHandle,
        db: Arc<Mutex<ClipStorage>>,
    ) -> mpsc::UnboundedSender<Command> {
        let mut active = self.commands.lock().unwrap();
        if let Some(tx) = active.as_ref().filter(|tx| !tx.is_closed()) {
            return tx.clone();
        }
        let host = Arc::new(Desktop {
            app: app.clone(),
            tracker: self.tracker.clone(),
        });
        let state = app.state::<AppState>();
        let enabled = state.remote_config.lock().unwrap().features.device_sync;
        let (engine, requests) = Engine::new(db, host, app.config().identifier.clone(), enabled);
        let (tx, rx) = mpsc::unbounded_channel();
        tauri::async_runtime::spawn(engine.run(rx, requests));
        *active = Some(tx.clone());
        tx
    }

    pub fn resume(&self, app: &AppHandle, db: &Arc<Mutex<ClipStorage>>) {
        if db.lock().unwrap().is_paired() {
            self.start(app, db.clone());
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Some(tx) = self.commands.lock().unwrap().as_ref() {
            if tx.send(Command::SetEnabled(enabled)).is_err() {
                log::warn!("Sync stopped before applying the feature switch");
            }
        }
    }

    pub fn shutdown(&self) {
        if let Some(tx) = self.commands.lock().unwrap().take() {
            let _ = tx.send(Command::Stop(oneshot::channel().0));
        }
    }

    pub async fn migrate(
        &self,
        app: &AppHandle,
        source_path: String,
        new_path: String,
        delete_old: bool,
    ) -> Result<Option<String>, String> {
        let _guard = self.migration.lock().await;
        let active = self.commands.lock().unwrap().take();
        if let Some(tx) = active {
            let (done, rx) = oneshot::channel();
            tx.send(Command::Stop(done)).map_err(|_| "Sync stopped")?;
            rx.await.map_err(|e| e.to_string())?;
        }
        let handle = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            crate::migration::migrate_data_location(
                &handle,
                &handle.state::<AppState>(),
                source_path,
                new_path,
                delete_old,
            )
        })
        .await;
        self.resume(app, &app.state::<AppState>().storage);
        result.map_err(|e| e.to_string())?
    }
}

async fn request<T>(app: AppHandle, build: impl FnOnce(Reply<T>) -> Command) -> Result<T, String> {
    let state = app.state::<AppState>();
    let (reply, rx) = oneshot::channel();
    {
        let _guard = state.sync.migration.lock().await;
        state
            .sync
            .start(&app, state.storage.clone())
            .send(build(reply))
            .map_err(|_| "Sync unavailable")?;
    }
    rx.await.map_err(|_| "Sync stopped".to_owned())?
}

#[tauri::command]
pub async fn get_remote_file_status(app: AppHandle, id: String) -> Result<files::Status, String> {
    request(app, |reply| Command::FileStatus(id, reply)).await
}

#[tauri::command]
pub async fn fetch_remote_files(app: AppHandle, id: String) -> Result<(), String> {
    request(app, |reply| Command::FetchFiles(id, reply)).await
}

#[tauri::command]
pub async fn cancel_remote_files(app: AppHandle, id: String) -> Result<(), String> {
    request(app, |reply| Command::CancelFiles(id, reply)).await
}

#[tauri::command]
pub async fn get_sync_status(app: AppHandle) -> Result<SyncStatus, String> {
    request(app, Command::Status).await
}
#[tauri::command]
pub async fn start_pairing(app: AppHandle) -> Result<PairingCode, String> {
    request(app, Command::Show).await
}
#[tauri::command]
pub async fn cancel_pairing(app: AppHandle) -> Result<(), String> {
    request(app, Command::Cancel).await
}
#[tauri::command]
pub async fn join_with_code(app: AppHandle, code: String) -> Result<SyncDevice, String> {
    request(app, |reply| Command::Enter(code, reply)).await
}
#[tauri::command]
pub async fn set_sync_choices(
    app: AppHandle,
    receive_to_clipboard: bool,
    sync_history: bool,
    sync_favorites: bool,
) -> Result<SyncStatus, String> {
    request(app, |reply| {
        Command::Choices(receive_to_clipboard, sync_history, sync_favorites, reply)
    })
    .await
}
#[tauri::command]
pub async fn rename_sync_device(
    app: AppHandle,
    id: Option<String>,
    name: String,
) -> Result<(), String> {
    request(app, |reply| Command::Rename(id, name, reply)).await
}
#[tauri::command]
pub async fn remove_sync_device(app: AppHandle, id: String) -> Result<(), String> {
    request(app, |reply| Command::Remove(id, reply)).await
}
#[tauri::command]
pub async fn leave_sync_group(app: AppHandle) -> Result<(), String> {
    request(app, Command::Leave).await
}
