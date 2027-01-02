mod cache;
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
    time::SystemTime,
};
use tauri::{AppHandle, Manager};

static RECOVERABLE: AtomicUsize = AtomicUsize::new(0);
static PHONE: Mutex<Option<(String, String)>> = Mutex::new(None);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    enabled: bool,
    introduced: bool,
    locale: String,
    phone: Option<String>,
    cache_dir: PathBuf,
    copy_from: Vec<PathBuf>,
}

fn config(app: &AppHandle) -> tauri::Result<Config> {
    let state = app.state::<AppState>();
    let settings = state.settings.get();
    let phone = PHONE.lock().unwrap().as_ref().map(|(_, name)| name.clone());
    let data = match &settings.custom_data_path {
        Some(path) => path.into(),
        None => app.path().app_data_dir()?,
    };
    Ok(Config {
        enabled: settings.pocket,
        introduced: state.settings.pocket_introduced(app),
        locale: settings.locale,
        phone,
        cache_dir: app.path().app_cache_dir()?,
        copy_from: vec![data.join("received"), std::env::temp_dir()],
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
    let config = config(app)?;
    let now = SystemTime::now();
    let items = cache::finished_items(&config.cache_dir, now);
    let copies = cache::expired_copies(&config.cache_dir, now);
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        let copies = cache::unused_copies(copies, &state.storage.lock().unwrap());
        cache::remove(items);
        cache::remove(copies);
    });
    platform::start(app, config)
}

pub fn stop(app: &AppHandle) {
    platform::stop();
    match app.path().app_cache_dir() {
        Ok(root) => cache::remove(cache::finished_items(&root, SystemTime::now())),
        Err(error) => log::warn!("Pocket cleanup: {error}"),
    }
}

pub fn written_text(app: &AppHandle, paths: &[String], limit: usize) -> Option<String> {
    cache::written_text(&app.path().app_cache_dir().ok()?, paths, limit)
}

fn introduced(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _guard = state.settings_write_lock.lock().unwrap();
        if let Err(error) = state.settings.mark_pocket_introduced(&app) {
            log::warn!("Pocket introduction: {error}");
        }
    });
}

fn disable(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let changes = [("pocket".to_owned(), false.into())].into_iter().collect();
        let state = app.state::<AppState>();
        if let Err(error) =
            crate::settings_update::update_settings_blocking(&app, &state, Some(changes))
        {
            log::error!("Turn off Pocket: {error}");
        }
    });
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

pub use platform::{finished, progress, receive, recover};
