use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(30);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const PROGRESS_STEP_BYTES: u64 = 256 * 1024;
const BETA_ENDPOINT: &str =
    "https://github.com/RustyPiano/ClipLeaf/releases/download/beta-channel/latest.json";

#[derive(Default)]
pub struct UpdateState {
    pending: Mutex<Option<Update>>,
    progress: Mutex<Option<UpdateProgress>>,
    ready_to_restart: AtomicBool,
}

#[derive(Clone, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateInfo {
    pub config: crate::remote_config::RemoteConfig,
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub body: Option<String>,
    pub date: Option<String>,
    pub ready_to_restart: bool,
    pub progress: Option<UpdateProgress>,
}

#[derive(Clone, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

fn info(app: &AppHandle, update: Option<&Update>) -> UpdateInfo {
    let state = app.state::<UpdateState>();
    let progress = state.progress.lock().unwrap().clone();
    UpdateInfo {
        config: app
            .state::<AppState>()
            .remote_config
            .lock()
            .unwrap()
            .clone(),
        progress,
        available: update.is_some(),
        current_version: app.package_info().version.to_string(),
        latest_version: update.map(|update| update.version.clone()),
        body: update.and_then(|update| update.body.clone()),
        date: update.and_then(|update| update.date.map(|date| date.to_string())),
        ready_to_restart: state.ready_to_restart.load(Ordering::SeqCst),
    }
}

pub fn is_ready_to_restart(app: &AppHandle) -> bool {
    app.try_state::<UpdateState>()
        .is_some_and(|state| state.ready_to_restart.load(Ordering::SeqCst))
}

fn is_busy(app: &AppHandle) -> bool {
    let state = app.state::<UpdateState>();
    state.progress.lock().unwrap().is_some() || state.ready_to_restart.load(Ordering::SeqCst)
}

pub fn pending_version(app: &AppHandle) -> Option<String> {
    let state = app.try_state::<UpdateState>()?;
    let pending = state.pending.lock().unwrap();
    pending.as_ref().map(|update| update.version.clone())
}

pub fn status(app: &AppHandle) -> UpdateInfo {
    let state = app.state::<UpdateState>();
    let pending = state.pending.lock().unwrap();
    info(app, pending.as_ref())
}

pub async fn check(app: &AppHandle) -> Result<UpdateInfo, String> {
    if is_busy(app) {
        return Ok(status(app));
    }
    let mut builder = app.updater_builder();
    if app.package_info().version.pre.starts_with("beta") {
        builder = builder
            .endpoints(vec![BETA_ENDPOINT.parse().unwrap()])
            .map_err(|e| format!("Failed to set beta update endpoint: {e}"))?;
    }
    if app.config().identifier != crate::identity::RELEASE_IDENTIFIER {
        builder = builder.version_comparator(|_, _| false);
    }
    let update = builder
        .build()
        .map_err(|e| format!("Failed to get updater: {e}"))?
        .check()
        .await
        .map_err(|e| format!("Failed to check for updates: {e}"))?;

    let result;
    let changed = {
        let state = app.state::<UpdateState>();
        let mut pending = state.pending.lock().unwrap();
        if is_busy(app) {
            return Ok(info(app, pending.as_ref()));
        }
        result = info(app, update.as_ref());
        let changed =
            pending.as_ref().map(|update| &update.version) != result.latest_version.as_ref();
        *pending = update;
        changed
    };

    if changed {
        log::info!(
            "Update check: current {}, latest {:?}",
            result.current_version,
            result.latest_version
        );
        crate::tray::update_tray_menu(app);
        let _ = app.emit("update-status", result.clone());
    }
    Ok(result)
}

pub async fn install(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<UpdateState>();
    let update = {
        let pending = state.pending.lock().unwrap();
        let update = pending
            .clone()
            .ok_or_else(|| "No update has been found; check for updates first".to_string())?;
        let mut progress = state.progress.lock().unwrap();
        if state.ready_to_restart.load(Ordering::SeqCst) {
            return Err("The update is already installed; restart ClipLeaf to finish".into());
        }
        if progress.is_some() {
            return Err("An update is already being installed".into());
        }
        *progress = Some(UpdateProgress {
            downloaded: 0,
            total: None,
        });
        update
    };
    let _ = app.emit("update-status", status(app));
    log::info!("Downloading and installing update {}", update.version);
    let mut downloaded: u64 = 0;
    let mut reported: u64 = 0;
    let progress_app = app.clone();
    let result = update
        .download_and_install(
            |chunk_length, total| {
                downloaded += chunk_length as u64;
                if downloaded - reported >= PROGRESS_STEP_BYTES || Some(downloaded) == total {
                    reported = downloaded;
                    let next = UpdateProgress { downloaded, total };
                    *progress_app.state::<UpdateState>().progress.lock().unwrap() =
                        Some(next.clone());
                    let _ = progress_app.emit("update-progress", next);
                }
            },
            || log::info!("Update download finished"),
        )
        .await
        .map_err(|e| format!("Failed to download or install the update: {e}"));

    if result.is_ok() {
        state.ready_to_restart.store(true, Ordering::SeqCst);
    }
    *state.progress.lock().unwrap() = None;
    let _ = app.emit("update-status", status(app));
    crate::usage::record(
        app,
        if result.is_ok() {
            crate::usage::Metric::Update
        } else {
            crate::usage::Metric::UpdateFailed
        },
    );
    result?;
    log::info!("Update {} installed; waiting for restart", update.version);
    crate::tray::update_tray_menu(app);
    Ok(())
}

pub fn read_cache(app: &AppHandle, name: &str) -> anyhow::Result<Option<String>> {
    let path = app.path().app_cache_dir()?.join(name);
    match std::fs::read_to_string(path) {
        Ok(json) => Ok(Some(json)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub async fn download_json(app: &AppHandle, url: &str, limit: usize) -> anyhow::Result<String> {
    #[cfg(not(windows))]
    anyhow::ensure!(
        rustls::crypto::CryptoProvider::get_default().is_some(),
        "The TLS provider is installed by the first update check"
    );
    let mut response = reqwest::Client::builder()
        .user_agent(format!("ClipLeaf/{}", app.package_info().version))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .get(url)
        .send()
        .await?;
    anyhow::ensure!(response.status().is_success(), "HTTP {}", response.status());
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            body.len() + chunk.len() <= limit,
            "Download exceeds {limit} bytes"
        );
        body.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8(body)?)
}

pub async fn save_cache(app: &AppHandle, name: &str, json: String) -> anyhow::Result<()> {
    let dir = app.path().app_cache_dir()?;
    let path = dir.join(name);
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(dir)?;
        let temporary = path.with_extension("download");
        std::fs::write(&temporary, json)?;
        std::fs::rename(temporary, path)
    })
    .await??;
    Ok(())
}

pub fn spawn_periodic_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            let enabled = app.state::<AppState>().settings.get().auto_check_updates;
            if enabled && !is_busy(&app) {
                if let Err(e) = check(&app).await {
                    log::warn!("Background update check failed: {e}");
                }
                if let Err(e) = crate::links::refresh(&app).await {
                    log::warn!("Tracking rules refresh failed: {e}");
                }
                if app.state::<AppState>().settings.get().auto_check_updates {
                    if let Err(e) = crate::remote_config::refresh(&app).await {
                        log::warn!("Remote config refresh failed: {e}");
                    }
                }
            }
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}
