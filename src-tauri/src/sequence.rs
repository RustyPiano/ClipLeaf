use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::mpsc;

use crate::paste::{ClipAction, UseOutcome, UseRequest};
use crate::storage::{ContentType, FrontendClipItem};
use crate::window::QuickBarSession;
use crate::{tray, window, AppState};

const PASTE: &str = "CommandOrControl+V";
const UNAVAILABLE: &str = "Paste sequence shortcut unavailable";

#[derive(Clone, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PasteProgress {
    completed: usize,
    total: usize,
    next: Option<FrontendClipItem>,
    fragment: Option<String>,
    fragment_type: Option<ContentType>,
    #[ts(type = "\"zh-CN\" | \"en\"")]
    locale: String,
}

#[derive(Default)]
enum Queue {
    #[default]
    Idle,
    Running(mpsc::Sender<Option<isize>>),
    Pausing,
    Paused(Vec<Step>),
}

#[derive(Default)]
pub struct PasteSequence {
    queue: Mutex<Queue>,
    progress: Mutex<Option<PasteProgress>>,
}

impl PasteSequence {
    fn start(&self, count: usize) -> Result<mpsc::Receiver<Option<isize>>, String> {
        let mut queue = self.queue.lock().unwrap();
        if matches!(*queue, Queue::Running(_) | Queue::Pausing) {
            return Err(UNAVAILABLE.into());
        }
        let (sender, receiver) = mpsc::channel(count);
        *queue = Queue::Running(sender);
        Ok(receiver)
    }

    fn push(&self, target: Option<isize>) {
        if let Queue::Running(sender) = &*self.queue.lock().unwrap() {
            let _ = sender.try_send(target);
        }
    }

    pub fn cancel(&self) {
        *self.queue.lock().unwrap() = Queue::Idle;
    }

    pub fn pause(&self) {
        let mut queue = self.queue.lock().unwrap();
        if matches!(*queue, Queue::Running(_)) {
            *queue = Queue::Pausing;
        }
    }

    fn finish(&self, mut steps: Vec<Step>, completed: usize) -> usize {
        let mut queue = self.queue.lock().unwrap();
        if matches!(*queue, Queue::Pausing) && completed < steps.len() {
            let remaining = steps.split_off(completed);
            let count = remaining.len();
            *queue = Queue::Paused(remaining);
            return count;
        }
        *queue = Queue::Idle;
        0
    }

    pub fn discard_paused(&self) {
        let mut queue = self.queue.lock().unwrap();
        if !matches!(*queue, Queue::Running(_)) {
            *queue = Queue::Idle;
        }
    }

    fn take_paused(&self) -> Result<Vec<Step>, String> {
        let mut queue = self.queue.lock().unwrap();
        let Queue::Paused(steps) = &mut *queue else {
            return Err(UNAVAILABLE.into());
        };
        let remaining = std::mem::take(steps);
        *queue = Queue::Idle;
        Ok(remaining)
    }

    pub fn active(&self) -> bool {
        matches!(*self.queue.lock().unwrap(), Queue::Running(_))
    }

    pub fn counts(&self) -> Option<(usize, usize)> {
        let progress = self.progress.lock().unwrap();
        progress.as_ref().map(|p| (p.completed, p.total))
    }

    fn update(&self, panel: &WebviewWindow, progress: Option<PasteProgress>) {
        *self.progress.lock().unwrap() = progress.clone();
        if let Err(error) = panel.emit_to("sequence", "paste-progress", progress) {
            log::error!("Could not update paste progress: {error}");
        }
        tray::update_indicator(panel.app_handle());
    }
}

#[tauri::command]
pub fn get_paste_progress(state: State<'_, AppState>) -> Result<Option<PasteProgress>, String> {
    Ok(state.sequence.progress.lock().unwrap().clone())
}

fn register_paste(app: &AppHandle) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(PASTE, |app, _, event| {
            if event.state == ShortcutState::Released {
                let state = app.state::<AppState>();
                match window::active_paste_target(app) {
                    Ok(target) => state.sequence.push(target),
                    Err(_) => state.sequence.cancel(),
                }
            }
        })
        .map_err(|_| UNAVAILABLE.to_owned())
}

#[cfg(not(target_os = "macos"))]
pub fn forward_paste(
    app: &AppHandle,
    send: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    app.global_shortcut()
        .unregister(PASTE)
        .map_err(|e| e.to_string())?;
    send()?;
    if state.sequence.active()
        && state
            .sequence
            .counts()
            .is_some_and(|(n, total)| n + 1 < total)
        && register_paste(app).is_err()
    {
        state.sequence.cancel();
        notify_stopped(app);
    }
    Ok(())
}

fn notify_stopped(app: &AppHandle) {
    let chinese = app.state::<AppState>().settings.get().locale == "zh-CN";
    if let Err(error) = app
        .notification()
        .builder()
        .title("ClipLeaf")
        .body(if chinese {
            "连续粘贴已停止，未能粘贴下一条。"
        } else {
            "Could not paste the next item. Sequence stopped."
        })
        .show()
    {
        log::warn!("Could not report paste sequence failure: {error}");
    }
}

async fn preview(state: &AppState, id: &str) -> Result<FrontendClipItem, String> {
    let storage = state.storage.clone();
    let id = id.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        storage
            .lock()
            .unwrap()
            .get_preview_by_id(&id)
            .map_err(|e| e.to_string())?
            .map(FrontendClipItem::from_preview)
            .ok_or_else(|| "Clip not found".to_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn release_keys(app: &AppHandle) {
    let keys = app.global_shortcut();
    for key in [PASTE, "Escape"] {
        if keys.is_registered(key) {
            if let Err(error) = keys.unregister(key) {
                log::error!("Failed to release sequence shortcut {key}: {error}");
            }
        }
    }
}

#[tauri::command]
pub async fn start_paste_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    templates: Option<std::collections::HashMap<String, String>>,
) -> Result<(), String> {
    let session = QuickBarSession::opened()?;
    validate_sequence(ids.len())?;
    let mut templates = templates.unwrap_or_default();
    if templates.values().map(String::len).sum::<usize>() > crate::paste::MAX_MERGE_BYTES {
        return Err("Merge exceeds the 50 MB content limit".into());
    }
    let storage = state.storage.clone();
    let selected = ids.clone();
    tauri::async_runtime::spawn_blocking(move || {
        storage
            .lock()
            .unwrap()
            .check_sequence_files(&selected)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut steps = ids
        .into_iter()
        .map(|id| match templates.remove(&id) {
            Some(text) => Step::Fragment(text),
            None => Step::Clip(id),
        })
        .collect();
    start(app, state, session, &mut steps).await
}

pub(crate) async fn start_files(
    app: AppHandle,
    state: State<'_, AppState>,
    session: QuickBarSession,
    paths: Vec<String>,
) -> Result<(), String> {
    validate_sequence(paths.len())?;
    start(
        app,
        state,
        session,
        &mut paths.into_iter().map(Step::File).collect(),
    )
    .await
}

#[tauri::command]
pub async fn start_fragment_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
    fragments: Vec<String>,
) -> Result<(), String> {
    let session = QuickBarSession::opened()?;
    validate_sequence(fragments.len())?;
    if fragments.iter().map(String::len).sum::<usize>() > crate::paste::MAX_MERGE_BYTES {
        return Err("Merge exceeds the 50 MB content limit".into());
    }
    start(
        app,
        state,
        session,
        &mut fragments.into_iter().map(Step::Fragment).collect(),
    )
    .await
}

enum Step {
    Clip(String),
    Fragment(String),
    File(String),
}

impl PasteProgress {
    async fn show_step(&mut self, state: &AppState, step: &Step) -> Result<(), String> {
        self.next = None;
        self.fragment = None;
        self.fragment_type = None;
        match step {
            Step::Clip(id) => self.next = Some(preview(state, id).await?),
            Step::Fragment(text) => {
                self.fragment_type = Some(ContentType::Text);
                self.fragment = Some(text.chars().take(160).collect());
            }
            Step::File(path) => {
                self.fragment_type = Some(ContentType::Files);
                self.fragment = std::path::Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            }
        }
        Ok(())
    }
}

fn validate_sequence(total: usize) -> Result<(), String> {
    if !(2..=10_000).contains(&total) {
        return Err("Select between 2 and 10000 clips".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn resume_paste_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let session = QuickBarSession::opened()?;
    let mut steps = state.sequence.take_paused()?;
    let result = start(app.clone(), state.clone(), session, &mut steps).await;
    if result.is_err()
        && session.check().is_ok()
        && window::get_window(&app, window::QUICKBAR_WINDOW_LABEL)?
            .is_visible()
            .map_err(|e| e.to_string())?
    {
        let remaining = steps.len();
        {
            let mut queue = state.sequence.queue.lock().unwrap();
            if !matches!(*queue, Queue::Idle) {
                return result;
            }
            *queue = Queue::Paused(steps);
        }
        app.emit_to(window::QUICKBAR_WINDOW_LABEL, "sequence-paused", remaining)
            .map_err(|e| e.to_string())?;
    }
    result
}

async fn start(
    app: AppHandle,
    state: State<'_, AppState>,
    session: QuickBarSession,
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    if crate::accessibility::level() == crate::accessibility::AccessLevel::Missing
        || (cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some())
    {
        return Err("Paste simulation unavailable".into());
    }
    let total = steps.len();
    let mut progress = PasteProgress {
        completed: 0,
        total,
        next: None,
        fragment: None,
        fragment_type: None,
        locale: state.settings.get().locale,
    };
    progress.show_step(&state, &steps[0]).await?;
    session.check()?;
    let panel = window::sequence_window(&app)?;
    let handle = panel.clone();
    let initial = progress.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(activate(&handle, session, initial));
    })
    .map_err(|e| e.to_string())?;
    let mut events = rx.await.map_err(|e| e.to_string())??;
    let steps = std::mem::take(steps);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut used = false;
        for (index, step) in steps.iter().enumerate() {
            let Ok(Some(target)) =
                tokio::time::timeout(Duration::from_secs(120), events.recv()).await
            else {
                break;
            };
            if events.is_closed() {
                break;
            }
            let result = match step {
                Step::Fragment(text) if text.is_empty() => Ok(UseOutcome::PasteRequested),
                Step::Fragment(text) => {
                    let text = text.clone();
                    crate::paste::use_fragment(&app, &state, target, move |writer| {
                        writer.text(&text)
                    })
                    .await
                }
                Step::File(path) => {
                    let path = path.clone();
                    crate::paste::use_fragment(&app, &state, target, move |writer| {
                        writer.file(path)
                    })
                    .await
                }
                Step::Clip(id) => {
                    let request = UseRequest {
                        ids: vec![id.clone()],
                        mode: crate::paste::PasteMode::Paste,
                        plain: state.settings.get().takes_plain_text(),
                        action: ClipAction::Next(target),
                    };
                    crate::paste::use_clips(&app, &state, request).await
                }
            };
            match result {
                Ok(outcome) => {
                    used |= matches!(step, Step::Clip(_));
                    if outcome != UseOutcome::PasteRequested {
                        break;
                    }
                }
                Err(_) => {
                    notify_stopped(&app);
                    break;
                }
            }
            progress.completed = index + 1;
            if events.is_closed() {
                break;
            }
            let Some(next) = steps.get(index + 1) else {
                break;
            };
            if progress.show_step(&state, next).await.is_err() {
                notify_stopped(&app);
                break;
            }
            state.sequence.update(&panel, Some(progress.clone()));
        }
        release_keys(&app);
        if used {
            let _ = app.emit("clips-used", ());
        }
        let remaining = state.sequence.finish(steps, progress.completed);
        if progress.completed == total {
            progress.next = None;
            progress.fragment = None;
            progress.fragment_type = None;
            state.sequence.update(&panel, Some(progress));
            tokio::time::sleep(Duration::from_millis(180)).await;
            #[cfg(target_os = "macos")]
            {
                let window = panel.clone();
                if let Err(error) =
                    panel.run_on_main_thread(move || window::invalidate_panel_shadow(&window))
                {
                    log::warn!("Could not refresh completion shadow: {error}");
                }
            }
            tokio::time::sleep(Duration::from_millis(1050)).await;
            if state.sequence.active() || state.sequence.counts() != Some((total, total)) {
                return;
            }
        }
        if let Err(error) = panel.hide() {
            log::error!("Could not hide paste progress: {error}");
        }
        state.sequence.update(&panel, None);
        if remaining > 0 {
            if let Err(error) =
                app.emit_to(window::QUICKBAR_WINDOW_LABEL, "sequence-paused", remaining)
            {
                state.sequence.discard_paused();
                log::error!("Could not offer remaining steps: {error}");
            }
        }
    });
    Ok(())
}

fn activate(
    panel: &WebviewWindow,
    session: QuickBarSession,
    progress: PasteProgress,
) -> Result<mpsc::Receiver<Option<isize>>, String> {
    session.check()?;
    let app = panel.app_handle();
    let state = app.state::<AppState>();
    let keys = app.global_shortcut();
    if keys.is_registered(PASTE) || keys.is_registered("Escape") {
        return Err(UNAVAILABLE.into());
    }
    let events = state.sequence.start(progress.total)?;
    if let Err(error) = register_paste(app) {
        state.sequence.cancel();
        return Err(error);
    }
    if keys
        .on_shortcut("Escape", |app, _, event| {
            if event.state == ShortcutState::Pressed {
                app.state::<AppState>().sequence.cancel();
            }
        })
        .is_err()
    {
        state.sequence.cancel();
        keys.unregister(PASTE).map_err(|e| e.to_string())?;
        return Err(UNAVAILABLE.into());
    }
    state.sequence.update(panel, Some(progress));
    let result = window::show_sequence_window(panel)
        .and_then(|()| session.check())
        .and_then(|()| window::hide_quickbar_and_restore(app, &state.quickbar_foreground_window));
    if let Err(error) = result {
        state.sequence.cancel();
        release_keys(app);
        state.sequence.update(panel, None);
        panel.hide().map_err(|e| e.to_string())?;
        return Err(error);
    }
    crate::usage::record(app, crate::usage::Metric::Sequence);
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_keeps_only_unpasted_steps_and_releases_the_listener() {
        let sequence = PasteSequence::default();
        let events = sequence.start(2).unwrap();
        sequence.pause();
        assert!(events.is_closed());
        let steps = vec![Step::Fragment("a".into()), Step::Fragment("b".into())];
        assert_eq!(sequence.finish(steps, 1), 1);
        assert!(
            matches!(sequence.take_paused().unwrap().as_slice(), [Step::Fragment(text)] if text=="b")
        );
        assert!(sequence.take_paused().is_err());
    }

    #[test]
    fn paste_steps_queue_each_release_and_discard_pending_work_on_cancel() {
        let steps = PasteSequence::default();
        let mut events = steps.start(4).unwrap();
        assert!(steps.start(4).is_err());
        steps.push(Some(1));
        assert_eq!(events.try_recv().unwrap(), Some(1));
        steps.push(Some(2));
        steps.push(Some(2));
        steps.push(Some(3));
        assert_eq!(events.try_recv().unwrap(), Some(2));
        assert_eq!(events.try_recv().unwrap(), Some(2));
        steps.cancel();
        assert!(events.is_closed());
        assert!(!steps.active());
    }
}
