#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(windows, test))]
mod shake;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod view;
#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
use self::windows as platform;
#[cfg(target_os = "macos")]
use macos as platform;

use crate::{phone, tray, AppState};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
use tauri::{AppHandle, Manager};

static RECOVERABLE: AtomicUsize = AtomicUsize::new(0);
static PHONE: Mutex<Option<(String, String)>> = Mutex::new(None);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    enabled: bool,
    locale: String,
    phone: Option<String>,
    cache_dir: PathBuf,
}

fn config(app: &AppHandle) -> tauri::Result<Config> {
    let settings = app.state::<AppState>().settings.get();
    let phone = PHONE.lock().unwrap().as_ref().map(|(_, name)| name.clone());
    Ok(Config {
        enabled: settings.pocket,
        locale: settings.locale,
        phone,
        cache_dir: app.path().app_cache_dir()?,
    })
}

pub fn recoverable() -> usize {
    RECOVERABLE.load(Ordering::Relaxed)
}

fn set_recoverable(app: &AppHandle, count: usize) {
    if RECOVERABLE.swap(count, Ordering::Relaxed) != count {
        tray::update_tray_menu(app);
    }
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    platform::start(app, config(app)?)
}

pub fn settings_changed(app: &AppHandle) {
    platform::update(app);
}

pub fn phone_changed(app: &AppHandle, connected: Option<(String, String)>) {
    *PHONE.lock().unwrap() = connected;
    platform::update(app);
}

fn send(app: &AppHandle, id: String, paths: Vec<String>, texts: Vec<String>) {
    let session = PHONE.lock().unwrap().as_ref().map(|(id, _)| id.clone());
    let sent = session.is_some_and(|session| {
        app.state::<phone::Service>()
            .send_pocket(app.clone(), &session, id.clone(), paths, texts)
            .is_ok()
    });
    if !sent {
        finished(app, &id, false);
    }
}

pub use platform::{finished, progress, receive, recover, stop};
