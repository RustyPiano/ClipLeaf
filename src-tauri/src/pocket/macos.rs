use super::Config;
use crate::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    ffi::{c_char, CStr, CString},
};
use tauri::{AppHandle, Manager};

extern "C" {
    fn pocket_start(config: *const c_char, callback: extern "C" fn(*const c_char));
    fn pocket_update(config: *const c_char);
    fn pocket_recover();
    fn pocket_receive(items: *const c_char);
    fn pocket_copy() -> bool;
    fn pocket_copy_failed();
    fn pocket_send_progress(event: *const c_char);
    fn pocket_send_finished(event: *const c_char);
    fn pocket_stop();
}

thread_local! {
    static APP: RefCell<Option<AppHandle>> = const { RefCell::new(None) };
    static THEME: RefCell<String> = RefCell::new("system".into());
}

fn encode(value: Value) -> CString {
    CString::new(value.to_string()).unwrap()
}

fn encode_config(config: &Config) -> tauri::Result<CString> {
    let mut value = serde_json::to_value(config)?;
    value["theme"] = THEME.with_borrow(Clone::clone).into();
    Ok(encode(value))
}

pub(super) fn start(app: &AppHandle, config: Config) -> tauri::Result<()> {
    let config = encode_config(&config)?;
    APP.set(Some(app.clone()));
    unsafe { pocket_start(config.as_ptr(), event) }
    Ok(())
}

pub fn stop() {
    APP.set(None);
    unsafe { pocket_stop() }
}

fn on_main(app: &AppHandle, action: impl FnOnce() + Send + 'static) {
    if let Err(e) = app.run_on_main_thread(action) {
        log::error!("Pocket main thread: {e}");
    }
}

pub(super) fn update(app: &AppHandle) {
    on_main(app, || {
        APP.with_borrow(|app| {
            let Some(app) = app else { return };
            match super::config(app).and_then(|config| encode_config(&config)) {
                Ok(json) => unsafe { pocket_update(json.as_ptr()) },
                Err(e) => log::error!("Pocket configuration: {e}"),
            }
        });
    });
}

#[tauri::command]
pub fn set_pocket_theme(app: AppHandle, theme: String) -> Result<(), String> {
    if !matches!(theme.as_str(), "light" | "dark" | "light-pink" | "system") {
        return Err("Invalid Pocket theme".into());
    }
    let handle = app.clone();
    app.run_on_main_thread(move || {
        THEME.set(theme);
        update(&handle);
    })
    .map_err(|e| e.to_string())
}

pub fn recover(app: &AppHandle) {
    on_main(app, || unsafe { pocket_recover() });
}

pub fn receive(app: &AppHandle, phone: &str, path: &str, image: bool) {
    let json = encode(json!({"phone": phone, "files": [{"path": path, "image": image}]}));
    on_main(app, move || unsafe { pocket_receive(json.as_ptr()) });
}

pub fn progress(app: &AppHandle, id: &str, percent: u8) {
    let json = encode(json!({"id": id, "percent": percent}));
    on_main(app, move || unsafe { pocket_send_progress(json.as_ptr()) });
}

pub fn finished(app: &AppHandle, id: &str, success: bool) {
    let error = (!success).then_some("failed");
    let json = encode(json!({"id": id, "error": error}));
    on_main(app, move || unsafe { pocket_send_finished(json.as_ptr()) });
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Event {
    Recoverable {
        count: usize,
    },
    Copy,
    Introduced,
    Disable,
    Send {
        id: String,
        paths: Vec<String>,
        texts: Vec<String>,
    },
    Log {
        status: String,
    },
}

extern "C" fn event(raw: *const c_char) {
    let Some(app) = APP.with_borrow(Clone::clone) else {
        return;
    };
    let bytes = unsafe { CStr::from_ptr(raw) }.to_bytes();
    let Ok(event) = serde_json::from_slice::<Event>(bytes) else {
        log::error!("Invalid Pocket event");
        return;
    };
    match event {
        Event::Log { status } => log::debug!("Pocket: {status}"),
        Event::Recoverable { count } => super::set_recoverable(&app, count),
        Event::Introduced => super::introduced(&app),
        Event::Disable => super::disable(&app),
        Event::Copy => {
            tauri::async_runtime::spawn_blocking(move || {
                let state = app.state::<AppState>();
                let Ok(_guard) = state.clipboard_use_lock.try_lock() else {
                    on_main(&app, || unsafe { pocket_copy_failed() });
                    return;
                };
                let handle = app.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                on_main(&app, move || {
                    if handle.state::<AppState>().sequence.active() {
                        unsafe { pocket_copy_failed() }
                    } else if !unsafe { pocket_copy() } {
                        log::warn!("Pocket copy failed");
                    }
                    let _ = tx.send(());
                });
                let _ = rx.recv();
            });
        }
        Event::Send { id, paths, texts } => super::send(&app, id, paths, texts),
    }
}
