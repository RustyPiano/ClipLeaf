use crate::{phone, tray, AppState};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    ffi::{c_char, CStr, CString},
    sync::atomic::{AtomicUsize, Ordering},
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
    static PHONE: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

static RECOVERABLE: AtomicUsize = AtomicUsize::new(0);

pub fn recoverable() -> usize {
    RECOVERABLE.load(Ordering::Relaxed)
}

fn encode(value: Value) -> CString {
    CString::new(value.to_string()).unwrap()
}

fn config(app: &AppHandle) -> tauri::Result<CString> {
    let settings = app.state::<AppState>().settings.get();
    let phone = PHONE.with_borrow(|value| value.as_ref().map(|(_, name)| name.clone()));
    Ok(encode(json!({
        "enabled": settings.pocket,
        "locale": settings.locale,
        "theme": THEME.with_borrow(Clone::clone),
        "phone": phone,
        "cacheDir": app.path().app_cache_dir()?,
    })))
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let config = config(app)?;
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

fn update() {
    APP.with_borrow(|app| {
        if let Some(app) = app {
            match config(app) {
                Ok(json) => unsafe { pocket_update(json.as_ptr()) },
                Err(e) => log::error!("Pocket configuration: {e}"),
            }
        }
    });
}

pub fn settings_changed(app: &AppHandle) {
    on_main(app, update);
}

pub fn phone_changed(app: &AppHandle, connected: Option<(String, String)>) {
    on_main(app, move || {
        PHONE.set(connected);
        update();
    });
}

#[tauri::command]
pub fn set_pocket_theme(app: AppHandle, theme: String) -> Result<(), String> {
    if !matches!(theme.as_str(), "light" | "dark" | "light-pink" | "system") {
        return Err("Invalid Pocket theme".into());
    }
    app.run_on_main_thread(move || {
        THEME.set(theme);
        update();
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

pub(crate) fn finished(app: &AppHandle, id: &str, success: bool) {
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
        Event::Recoverable { count } => {
            if RECOVERABLE.swap(count, Ordering::Relaxed) != count {
                tray::update_tray_menu(&app);
            }
        }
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
        Event::Send { id, paths, texts } => {
            let Some((session, _)) = PHONE.with_borrow(Clone::clone) else {
                finished(&app, &id, false);
                return;
            };
            let service = app.state::<phone::Service>();
            if service
                .send_pocket(app.clone(), &session, id.clone(), paths, texts)
                .is_err()
            {
                finished(&app, &id, false);
            }
        }
    }
}
