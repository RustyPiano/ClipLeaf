use arboard::{Clipboard, ImageData};
use clipboard_master::{CallbackResult, ClipboardHandler, Master};
use image::{DynamicImage, ImageBuffer, RgbaImage};
use std::collections::HashSet;
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::storage::{encode_file_paths, ClipItem, ContentType, CopyMarker};
use crate::{paste::CopyWrite, settings::Settings, AppState};

#[cfg(target_os = "macos")]
mod rtf;

const POLL_INTERVAL: Duration = Duration::from_millis(100);
#[cfg(any(target_os = "macos", test))]
const CONTENT_WAIT_LIMIT: Duration = Duration::from_secs(10);

struct Handler {
    app_handle: AppHandle,
    last_copied_by_us: Arc<Mutex<Option<CopyWrite>>>,
    last_marker: Option<(CopyMarker, Option<u64>)>,
    generation: u64,
    #[cfg(target_os = "macos")]
    front: std::cell::Cell<Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>>>,
}

struct ProcessedClipboardImage {
    content_png: Vec<u8>,
    thumbnail_png: Vec<u8>,
}

enum ClipboardSnapshot {
    Files(Vec<String>),
    Text { text: String, html: Option<String> },
    Image(ImageData<'static>),
}

fn clipboard_error_kind(error: &arboard::Error) -> &'static str {
    match error {
        arboard::Error::ContentNotAvailable => "ContentNotAvailable",
        arboard::Error::ClipboardOccupied => "ClipboardOccupied",
        arboard::Error::ClipboardNotSupported => "ClipboardNotSupported",
        arboard::Error::ConversionFailure => "ConversionFailure",
        _ => "Unknown",
    }
}

fn clipboard_format<T>(
    result: Result<T, arboard::Error>,
    failure: &mut Option<arboard::Error>,
) -> Result<Option<T>, arboard::Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(arboard::Error::ClipboardOccupied) => Err(arboard::Error::ClipboardOccupied),
        Err(error) => {
            log::error!("Clipboard read: {}", clipboard_error_kind(&error));
            *failure = Some(error);
            Ok(None)
        }
    }
}

fn read_snapshot_once() -> Result<Option<ClipboardSnapshot>, arboard::Error> {
    let mut clipboard = Clipboard::new().inspect_err(|error| {
        if !matches!(
            error,
            arboard::Error::ClipboardOccupied | arboard::Error::ContentNotAvailable
        ) {
            log::error!("Clipboard creation: {}", clipboard_error_kind(error));
        }
    })?;
    let mut failure = None;
    if let Some(paths) = clipboard_format(clipboard.get().file_list(), &mut failure)? {
        let paths: Vec<String> = paths
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|path| !path.is_empty())
            .collect();
        if !paths.is_empty() {
            return Ok(Some(ClipboardSnapshot::Files(paths)));
        }
    }

    if let Some(text) = clipboard_format(clipboard.get_text(), &mut failure)? {
        if !text.is_empty() {
            let html = clipboard_format(clipboard.get().html(), &mut failure)?
                .filter(|html| !html.is_empty());
            return Ok(Some(ClipboardSnapshot::Text { text, html }));
        }
    }

    if let Some(image) = clipboard_format(clipboard.get_image(), &mut failure)? {
        return Ok(Some(ClipboardSnapshot::Image(image)));
    }

    match failure {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

fn read_clipboard_snapshot(
    mut unchanged: impl FnMut() -> bool,
    mut allowed: impl FnMut() -> Result<bool, arboard::Error>,
    mut read: impl FnMut() -> Result<Option<ClipboardSnapshot>, arboard::Error>,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> Result<Option<ClipboardSnapshot>, ()> {
    let deadline = elapsed() + Duration::from_millis(200);
    let interval = Duration::from_millis(10);
    while unchanged() {
        let result = match allowed() {
            Ok(true) => read(),
            Ok(false) => return Err(()),
            Err(error) => Err(error),
        };
        match result {
            Ok(snapshot) => return unchanged().then_some(snapshot).ok_or(()),
            Err(arboard::Error::ClipboardOccupied) => {
                if elapsed() + interval >= deadline {
                    log::error!("Clipboard read: ClipboardOccupied");
                    break;
                }
                wait(interval);
            }
            Err(_) => break,
        }
    }
    Err(())
}

#[cfg(any(target_os = "macos", test))]
fn wait_for_clipboard_content(
    mut read: impl FnMut() -> Result<Option<ClipboardSnapshot>, ()>,
    mut allowed: impl FnMut() -> bool,
    unchanged: impl Fn() -> bool,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> Option<ClipboardSnapshot> {
    while unchanged() && allowed() {
        if let Some(snapshot) = read().ok()? {
            return (allowed() && unchanged()).then_some(snapshot);
        }
        let remaining = CONTENT_WAIT_LIMIT.saturating_sub(elapsed());
        if remaining.is_zero() || !unchanged() {
            break;
        }
        wait(remaining.min(POLL_INTERVAL));
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn settled(
    mut shape: impl FnMut() -> Vec<usize>,
    unchanged: impl Fn() -> bool,
    mut wait: impl FnMut(Duration),
) -> bool {
    let mut before = shape();
    let mut repeats = 0;
    while !before.is_empty() && repeats < 5 {
        wait(Duration::from_millis(10));
        if !unchanged() {
            return false;
        }
        let after = shape();
        repeats = if after == before { repeats + 1 } else { 0 };
        before = after;
    }
    !before.is_empty()
}

#[cfg(target_os = "macos")]
fn pasteboard_shape() -> Vec<usize> {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSPasteboard::generalPasteboard()
            .pasteboardItems()
            .map(|items| items.iter().map(|item| item.types().len()).collect())
            .unwrap_or_default()
    })
}

fn snapshot_marker(snapshot: &ClipboardSnapshot) -> CopyMarker {
    match snapshot {
        ClipboardSnapshot::Files(paths) => {
            CopyMarker::from_payload(ContentType::Files, encode_file_paths(paths).as_bytes())
        }
        ClipboardSnapshot::Text { text, .. } => {
            CopyMarker::from_payload(ContentType::Text, text.as_bytes())
        }
        ClipboardSnapshot::Image(image) => {
            CopyMarker::from_normalized_image_parts(image.width, image.height, image.bytes.as_ref())
        }
    }
}

fn record_marker_and_decide_dispatch(
    marker: &CopyMarker,
    last_marker: &mut Option<(CopyMarker, Option<u64>)>,
    needs_rewrite: bool,
    self_copied: bool,
    sequence: Option<u64>,
) -> bool {
    if self_copied {
        *last_marker = sequence.is_none().then(|| (marker.clone(), None));
        return false;
    }
    if last_marker
        .as_ref()
        .is_some_and(|(last, seq)| last == marker && *seq == sequence)
        && !needs_rewrite
    {
        return false;
    }
    *last_marker = Some((marker.clone(), sequence));
    true
}

#[cfg(target_os = "macos")]
impl Handler {
    fn remember_front_application(&self) {
        if self
            .app_handle
            .state::<AppState>()
            .settings
            .has_ignored_apps()
        {
            self.front.set(front_application());
        } else {
            self.front.set(None);
        }
    }
}

impl ClipboardHandler for Handler {
    fn sleep_interval(&self) -> Duration {
        #[cfg(target_os = "macos")]
        self.remember_front_application();
        POLL_INTERVAL
    }

    fn on_clipboard_change(&mut self) -> CallbackResult {
        let start = Instant::now();
        let app_handle = &self.app_handle;
        let state = app_handle.state::<AppState>();
        let generation = state
            .capture_generation
            .load(std::sync::atomic::Ordering::SeqCst);
        #[cfg(target_os = "macos")]
        let captured_at = crate::storage::current_timestamp();
        #[cfg(target_os = "macos")]
        let current = front_application();
        #[cfg(target_os = "macos")]
        let previous = self.front.replace(current.clone());
        if self.generation != generation {
            self.last_marker = None;
            self.generation = generation;
        }
        let settings = state.settings.get();
        if settings.capture_paused {
            return CallbackResult::Next;
        }
        let sequence = crate::paste::clipboard_sequence();
        if settings.ignore_concealed && sequence.is_none() {
            log::warn!("Cannot verify clipboard sequence for privacy checks");
            return CallbackResult::Next;
        }
        #[cfg(target_os = "macos")]
        let [source_app, source_id] = application_identity(
            current
                .as_deref()
                .filter(|app| app.processIdentifier() != std::process::id() as i32),
        );
        #[cfg(target_os = "macos")]
        let previous_identity = application_identity(previous.as_deref());
        #[cfg(target_os = "macos")]
        let is_excluded = |settings: &Settings| {
            excluded(
                previous_identity.each_ref().map(Option::as_deref),
                [source_id.as_deref(), source_app.as_deref()],
                &settings.ignored_apps,
            )
        };
        #[cfg(target_os = "macos")]
        if is_excluded(&settings) {
            return CallbackResult::Next;
        }

        let elapsed = || start.elapsed();
        let unchanged = || {
            #[cfg(target_os = "macos")]
            if elapsed() > CONTENT_WAIT_LIMIT {
                return false;
            }
            sequence == crate::paste::clipboard_sequence()
                && generation
                    == state
                        .capture_generation
                        .load(std::sync::atomic::Ordering::SeqCst)
                && !state.settings.get().capture_paused
        };
        let read = || {
            read_clipboard_snapshot(
                unchanged,
                || {
                    if !state.settings.get().ignore_concealed {
                        return Ok(true);
                    }
                    if sequence.is_none() {
                        return Ok(false);
                    }
                    #[cfg(windows)]
                    {
                        windows_capture_allowed()
                    }
                    #[cfg(not(windows))]
                    {
                        Ok(privacy_allows_capture(clipboard_has_sensitive_marker()))
                    }
                },
                read_snapshot_once,
                elapsed,
                std::thread::sleep,
            )
        };
        #[cfg(target_os = "macos")]
        let Some(snapshot) = wait_for_clipboard_content(
            || {
                if !settled(pasteboard_shape, unchanged, std::thread::sleep) {
                    return Ok(None);
                }
                let mut snapshot = read()?;
                if let Some(ClipboardSnapshot::Text { text, html }) = &mut snapshot {
                    if html.is_none() {
                        *html = rtf::clipboard_html(text, settings.max_text_bytes);
                    }
                }
                Ok(snapshot)
            },
            || {
                let settings = state.settings.get();
                !is_excluded(&settings)
                    && (!settings.ignore_concealed
                        || privacy_allows_capture(clipboard_has_sensitive_marker()))
            },
            unchanged,
            elapsed,
            |delay| {
                self.remember_front_application();
                std::thread::sleep(delay);
            },
        ) else {
            return CallbackResult::Next;
        };
        #[cfg(not(target_os = "macos"))]
        let Ok(Some(snapshot)) = read() else {
            return CallbackResult::Next;
        };
        #[cfg(not(target_os = "macos"))]
        let captured_at = crate::storage::current_timestamp();
        #[cfg(target_os = "macos")]
        let settings = state.settings.get();
        let marker = snapshot_marker(&snapshot);

        let capture_rich_text = matches!(&snapshot, ClipboardSnapshot::Text { html: Some(_), .. })
            && settings.strips_rich_text_at_capture();
        let cleaned_text = match &snapshot {
            ClipboardSnapshot::Text { text, html } => {
                clean_captured_text(app_handle, text, html.is_some(), &settings)
            }
            _ => None,
        };
        if !record_marker_and_decide_dispatch(
            &marker,
            &mut self.last_marker,
            capture_rich_text || cleaned_text.is_some(),
            is_self_copied(&self.last_copied_by_us, &marker, sequence),
            sequence,
        ) {
            return CallbackResult::Next;
        }

        #[cfg(target_os = "macos")]
        let app_icon = match (&source_app, current) {
            (Some(name), Some(front)) if !SAVED_APP_ICONS.lock().unwrap().contains(name) => {
                front.icon().map(|icon| render_app_icon(&icon))
            }
            _ => None,
        };
        #[cfg(not(target_os = "macos"))]
        let (source_app, app_icon) = (None::<String>, None);
        if let (Some(name), Some(icon)) = (&source_app, app_icon) {
            save_app_icon(app_handle, name, icon);
        }

        match snapshot {
            ClipboardSnapshot::Files(paths) => process_files_change(
                app_handle,
                paths,
                source_app,
                captured_at,
                &settings,
                generation,
            ),
            ClipboardSnapshot::Text { text, html } => {
                if let Some(rewrite) = capture_text(
                    &text,
                    html,
                    cleaned_text,
                    source_app,
                    captured_at,
                    &settings,
                    |item| save_to_storage(app_handle, item, generation),
                ) {
                    rewrite_live_text(app_handle, &text, rewrite, sequence);
                }
            }
            ClipboardSnapshot::Image(image) => process_image_change(
                app_handle,
                image,
                source_app,
                captured_at,
                settings.max_image_dimension,
                generation,
            ),
        }

        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        crate::usage::record(&self.app_handle, crate::usage::Metric::CaptureFailed);
        log::error!("Clipboard error: {:?}", error.kind());
        CallbackResult::Next
    }
}

pub fn start_monitor(
    app_handle: AppHandle,
    last_copied_by_us: Arc<Mutex<Option<CopyWrite>>>,
) -> Result<(), String> {
    let handler = move || Handler {
        app_handle,
        last_copied_by_us,
        last_marker: None,
        generation: 0,
        #[cfg(target_os = "macos")]
        front: std::cell::Cell::new(None),
    };
    #[cfg(target_os = "linux")]
    if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("x11") {
        let watch = X11SelectionWatch::connect()?;
        std::thread::spawn(move || {
            if let Err(error) = watch.run(handler()) {
                panic!("Clipboard monitoring stopped: {error}");
            }
        });
        return Ok(());
    }

    let (ready_sender, ready_receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut master = match Master::new(handler()) {
            Ok(master) => master,
            Err(e) => {
                ready_sender
                    .send(Err(format!("Failed to create clipboard master: {e}")))
                    .expect("start_monitor waits for the ready message");
                return;
            }
        };
        ready_sender
            .send(Ok(()))
            .expect("start_monitor waits for the ready message");
        if let Err(e) = master.run() {
            panic!("Clipboard monitoring stopped: {e}");
        }
    });

    ready_receiver
        .recv()
        .map_err(|e| format!("Clipboard monitor failed to start: {e}"))?
}

fn clean_captured_text(
    app_handle: &AppHandle,
    text: &str,
    has_html: bool,
    settings: &Settings,
) -> Option<String> {
    if !settings.clean_tracking_links
        || text.len() > settings.max_text_bytes
        || (has_html && !settings.strips_rich_text_at_capture())
    {
        return None;
    }
    let cleaned = crate::links::current(app_handle)
        .clean_copied_text(text, &settings.tracking_excluded_domains)?;
    (!cleaned.removed.is_empty()).then_some(cleaned.text)
}

#[derive(Debug, PartialEq, Eq)]
struct LiveRewrite {
    html: Option<String>,
    text: String,
}

fn rewrite_live_text(
    app_handle: &AppHandle,
    text: &str,
    rewrite: LiveRewrite,
    sequence: Option<u64>,
) {
    let state = app_handle.state::<AppState>();
    let Ok(_operation) = state.clipboard_use_lock.try_lock() else {
        log::debug!("Skipping the clipboard rewrite: a clipboard use is in flight");
        return;
    };
    if state.settings.get().capture_paused {
        return;
    }
    let marker = CopyMarker::from_payload(ContentType::Text, text.as_bytes());
    if is_self_copied(&state.last_copied_by_us, &marker, sequence) {
        return;
    }
    let unchanged = match sequence {
        Some(sequence) => crate::paste::clipboard_sequence() == Some(sequence),
        None => {
            let Ok(mut clipboard) = Clipboard::new() else {
                return;
            };
            !clipboard
                .get()
                .file_list()
                .is_ok_and(|paths| !paths.is_empty())
                && clipboard.get_text().ok().as_deref() == Some(text)
                && clipboard.get().html().ok() == rewrite.html
        }
    };
    if !unchanged {
        return;
    }
    if let Err(e) =
        crate::paste::write_plain_text_to_system_clipboard(&rewrite.text, &state.last_copied_by_us)
    {
        log::warn!("Failed to rewrite the clipboard as plain text: {}", e);
    }
}

fn process_files_change(
    app_handle: &AppHandle,
    paths: Vec<String>,
    source_app: Option<String>,
    captured_at: f64,
    settings: &Settings,
    generation: u64,
) {
    let content = encode_file_paths(&paths).into_bytes();

    if content.len() > settings.max_text_bytes {
        log::info!(
            "Skipping files clip: {} bytes exceeds max_text_bytes ({})",
            content.len(),
            settings.max_text_bytes
        );
        return;
    }

    log::info!("Files clipboard changed: {} path(s)", paths.len());
    let item = ClipItem {
        id: Uuid::new_v4().to_string(),
        content,
        thumbnail: None,
        content_type: ContentType::Files,
        timestamp: captured_at,
        is_pinned: false,
        pin_order: None,
        label: None,
        source_app,
        html: None,
        original_text: None,
    };
    save_to_storage(app_handle, item, generation);
}

fn process_image_change(
    app_handle: &AppHandle,
    image: ImageData<'static>,
    source_app: Option<String>,
    captured_at: f64,
    max_image_dimension: u32,
    generation: u64,
) {
    let width = image.width;
    let height = image.height;
    let rgba_bytes = image.bytes.into_owned();
    log::info!(
        "Image clipboard changed: {}x{}, {} RGBA bytes",
        width,
        height,
        rgba_bytes.len()
    );

    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        match process_clipboard_image(width, height, rgba_bytes, max_image_dimension) {
            Ok(processed) => {
                let item = ClipItem {
                    id: Uuid::new_v4().to_string(),
                    content: processed.content_png,
                    thumbnail: Some(processed.thumbnail_png),
                    content_type: ContentType::Image,
                    timestamp: captured_at,
                    is_pinned: false,
                    pin_order: None,
                    label: None,
                    source_app,
                    html: None,
                    original_text: None,
                };
                save_to_storage(&app_handle, item, generation);
            }
            Err(e) => log::error!("Failed to process clipboard image: {}", e),
        }
    });
}

fn is_self_copied(
    last_copied_by_us: &Arc<Mutex<Option<CopyWrite>>>,
    expected_marker: &CopyMarker,
    sequence: Option<u64>,
) -> bool {
    last_copied_by_us
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|write| write.matches(expected_marker, sequence))
}

pub(crate) fn emit_history_trimmed(app: &AppHandle, removed: Vec<String>) {
    if removed.is_empty() {
        return;
    }
    if let Err(error) = app.emit("history-trimmed", removed) {
        log::error!("Failed to report trimmed history: {error}");
    }
}

fn save_to_storage(app_handle: &AppHandle, item: ClipItem, generation: u64) -> bool {
    use crate::storage::FrontendClipItem;
    use crate::tray::update_tray_menu;

    let state = app_handle.state::<AppState>();
    let result = {
        let storage = state.storage.lock().unwrap();
        if generation
            != state
                .capture_generation
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            return false;
        }
        let max_history_items = state.settings.get().max_history_items;

        storage
            .insert(&item, max_history_items)
            .and_then(|(existing_id, removed)| {
                emit_history_trimmed(app_handle, removed);
                storage.get_preview_by_id(existing_id.as_deref().unwrap_or(&item.id))
            })
            .map(|preview| {
                if let Some(item) = preview {
                    app_handle
                        .emit("clipboard-changed", FrontendClipItem::from_preview(item))
                        .ok();
                    true
                } else {
                    false
                }
            })
    };

    match result {
        Ok(true) => {
            update_tray_menu(app_handle);
            true
        }
        Ok(false) => {
            log::debug!("Captured item was already outside the history limit");
            true
        }
        Err(e) => {
            crate::usage::record(app_handle, crate::usage::Metric::CaptureFailed);
            log::error!("Failed to save clipboard item: {}", e);
            false
        }
    }
}

fn process_clipboard_image(
    width: usize,
    height: usize,
    rgba_bytes: Vec<u8>,
    max_image_dimension: u32,
) -> Result<ProcessedClipboardImage, String> {
    const THUMBNAIL_SIZE: u32 = 256;

    let image: RgbaImage = ImageBuffer::from_raw(width as u32, height as u32, rgba_bytes)
        .ok_or_else(|| "Invalid clipboard image buffer dimensions".to_string())?;
    let image = DynamicImage::ImageRgba8(image);
    let image = downscale_if_oversized(image, max_image_dimension);

    let content_png = encode_png(&image)?;
    let thumbnail_png = if image.width() <= THUMBNAIL_SIZE && image.height() <= THUMBNAIL_SIZE {
        content_png.clone()
    } else {
        encode_png(&image.resize(
            THUMBNAIL_SIZE,
            THUMBNAIL_SIZE,
            image::imageops::FilterType::Lanczos3,
        ))?
    };

    log::info!(
        "Processed clipboard image: {}x{} -> {} bytes, thumbnail {} bytes",
        image.width(),
        image.height(),
        content_png.len(),
        thumbnail_png.len()
    );

    Ok(ProcessedClipboardImage {
        content_png,
        thumbnail_png,
    })
}

fn encode_png(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut buffer),
            image::ImageFormat::Png,
        )
        .map_err(|e| format!("Failed to encode PNG: {}", e))?;
    Ok(buffer)
}

fn downscale_if_oversized(image: DynamicImage, max_dimension: u32) -> DynamicImage {
    if max_dimension == 0 {
        return image;
    }

    let longest_side = image.width().max(image.height());
    if longest_side <= max_dimension {
        return image;
    }

    log::info!(
        "Downsampling oversized clipboard image {}x{} to fit within {}px",
        image.width(),
        image.height(),
        max_dimension
    );
    image.resize(
        max_dimension,
        max_dimension,
        image::imageops::FilterType::Lanczos3,
    )
}

#[tauri::command]
pub async fn copy_example(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "Clipboard busy")?;
    let marker = state.last_copied_by_us.clone();
    let generation = state
        .capture_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let settings = app.state::<AppState>().settings.get();
        if settings.capture_paused
            || app_name_matches_ignore_list("ClipLeaf", &settings.ignored_apps)
        {
            return Err("Recording disabled".into());
        }
        let text = if settings.locale == "zh-CN" {
            "这是我用 ClipLeaf 复制的第一段文字。"
        } else {
            "This is my first clip in ClipLeaf."
        };
        crate::paste::write_plain_text_to_system_clipboard(text, &marker)?;
        let mut saved = false;
        capture_text(
            text,
            None,
            None,
            Some("ClipLeaf".into()),
            crate::storage::current_timestamp(),
            &settings,
            |item| {
                saved = save_to_storage(&app, item, generation);
                saved
            },
        );
        if !saved {
            return Err("Failed to save sample".into());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn capture_text(
    text: &str,
    html: Option<String>,
    cleaned_text: Option<String>,
    source_app: Option<String>,
    captured_at: f64,
    settings: &Settings,
    save: impl FnOnce(ClipItem) -> bool,
) -> Option<LiveRewrite> {
    if text.len() > settings.max_text_bytes {
        log::info!(
            "Skipping text clip: {} bytes exceeds max_text_bytes ({})",
            text.len(),
            settings.max_text_bytes
        );
        return None;
    }
    if settings.skip_secrets {
        if let Some(kind) = [Some(text), cleaned_text.as_deref()]
            .into_iter()
            .flatten()
            .find_map(crate::secrets::detect_secret)
        {
            log::info!("Skipping captured secret ({kind})");
            return None;
        }
    }

    let rewrite = ((settings.strips_rich_text_at_capture() && html.is_some())
        || cleaned_text.is_some())
    .then(|| LiveRewrite {
        html: html.clone(),
        text: cleaned_text.clone().unwrap_or_else(|| text.to_string()),
    });
    let html = html.filter(|value| {
        cleaned_text.is_none()
            && value.len() <= settings.max_text_bytes
            && (!settings.skip_secrets || crate::secrets::detect_secret(value).is_none())
    });
    let item = ClipItem {
        id: Uuid::new_v4().to_string(),
        content: cleaned_text.as_deref().unwrap_or(text).as_bytes().to_vec(),
        thumbnail: None,
        content_type: ContentType::Text,
        timestamp: captured_at,
        is_pinned: false,
        pin_order: None,
        label: None,
        source_app,
        html,
        original_text: cleaned_text.is_some().then(|| text.to_string()),
    };
    log::info!("Text clipboard changed: {} chars", text.len());
    if save(item) {
        rewrite
    } else {
        None
    }
}

#[cfg(any(target_os = "macos", test))]
fn excluded(previous: [Option<&str>; 2], current: [Option<&str>; 2], ignored: &[String]) -> bool {
    previous
        .into_iter()
        .chain(current)
        .flatten()
        .any(|id| app_name_matches_ignore_list(id, ignored))
}

fn app_name_matches_ignore_list(app_name: &str, ignored_apps: &[String]) -> bool {
    let app_name = app_name.to_lowercase();
    ignored_apps
        .iter()
        .any(|ignored| ignored.to_lowercase() == app_name)
}

#[cfg(target_os = "macos")]
fn clipboard_has_sensitive_marker() -> Result<bool, String> {
    use objc2_app_kit::NSPasteboard;

    const IGNORED_PASTEBOARD_TYPES: &[&str] = &[
        "org.nspasteboard.ConcealedType",
        "org.nspasteboard.TransientType",
        "org.nspasteboard.AutoGeneratedType",
    ];

    objc2::rc::autoreleasepool(|_| {
        let types = NSPasteboard::generalPasteboard()
            .types()
            .ok_or("Could not read pasteboard types")?;
        Ok(types
            .iter()
            .any(|kind| IGNORED_PASTEBOARD_TYPES.contains(&kind.to_string().as_str())))
    })
}

fn privacy_allows_capture(marker: Result<bool, String>) -> bool {
    match marker {
        Ok(sensitive) => !sensitive,
        Err(_) => {
            log::warn!("Could not verify clipboard privacy markers");
            false
        }
    }
}

#[cfg(windows)]
fn windows_capture_allowed() -> Result<bool, arboard::Error> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};

    unsafe {
        OpenClipboard(HWND(std::ptr::null_mut())).map_err(|_| arboard::Error::ClipboardOccupied)?;
        let exclude = windows_clipboard_format("ExcludeClipboardContentFromMonitorProcessing");
        let include = windows_clipboard_format("CanIncludeInClipboardHistory");
        let marker = if exclude == 0 || include == 0 {
            Err("Failed to register clipboard privacy formats".into())
        } else if windows_clipboard_format_available(exclude) {
            Ok(true)
        } else if windows_clipboard_format_available(include) {
            windows_clipboard_dword(include)
                .map(|value| value == 0)
                .ok_or_else(|| "Could not read CanIncludeInClipboardHistory".to_string())
        } else {
            Ok(false)
        };
        let closed = CloseClipboard().map_err(|e| format!("Failed to close clipboard: {e}"));
        Ok(privacy_allows_capture(closed.and(marker)))
    }
}

#[cfg(target_os = "windows")]
fn windows_clipboard_format(name: &str) -> u32 {
    use windows::core::PCWSTR;
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;

    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { RegisterClipboardFormatW(PCWSTR(wide_name.as_ptr())) }
}

#[cfg(target_os = "windows")]
fn windows_clipboard_format_available(format: u32) -> bool {
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;

    format != 0 && unsafe { IsClipboardFormatAvailable(format).is_ok() }
}

#[cfg(target_os = "windows")]
fn windows_clipboard_dword(format: u32) -> Option<u32> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        if GlobalSize(memory) < std::mem::size_of::<u32>() {
            return None;
        }

        let data = GlobalLock(memory);
        if data.is_null() {
            return None;
        }

        let value = data.cast::<u32>().read_unaligned();
        let _ = GlobalUnlock(memory);
        Some(value)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn clipboard_has_sensitive_marker() -> Result<bool, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, WindowClass};
    use x11rb::rust_connection::RustConnection;

    let (connection, screen) = RustConnection::connect(None)
        .map_err(|e| format!("Failed to connect to the X11 display: {e}"))?;
    let screen = &connection.setup().roots[screen];
    let window = connection
        .generate_id()
        .map_err(|e| format!("Failed to allocate an X11 window id: {e}"))?;
    connection
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            screen.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new(),
        )
        .map_err(|e| e.to_string())?
        .check()
        .map_err(|e| format!("Failed to create the X11 clipboard probe window: {e}"))?;

    let clipboard = x11_atom(&connection, "CLIPBOARD")?;
    let owner = connection
        .get_selection_owner(clipboard)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| format!("Failed to query the X11 clipboard owner: {e}"))?
        .owner;
    if owner == x11rb::NONE {
        return Ok(false);
    }

    let probe = X11ClipboardProbe {
        connection: &connection,
        window,
        clipboard,
        property: x11_atom(&connection, "CLIPLEAF_PRIVACY_MARKER")?,
        incr: x11_atom(&connection, "INCR")?,
    };
    let password_hint = x11_atom(&connection, "x-kde-passwordManagerHint")?;
    let targets = probe.read(x11_atom(&connection, "TARGETS")?, "TARGETS")?;
    let has_password_hint = targets
        .value32()
        .ok_or("The X11 clipboard owner returned TARGETS in a non-32-bit format")?
        .any(|target| target == password_hint);
    if !has_password_hint {
        return Ok(false);
    }

    let secret = probe
        .read(password_hint, "x-kde-passwordManagerHint")?
        .value
        == b"secret";
    if secret {
        log::info!("Skipping X11 clipboard marked with x-kde-passwordManagerHint=secret");
    }
    Ok(secret)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
struct X11SelectionWatch {
    connection: x11rb::rust_connection::RustConnection,
    clipboard: u32,
    changes: u64,
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl X11SelectionWatch {
    fn connect() -> Result<Self, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xfixes::{ConnectionExt, SelectionEventMask};
        use x11rb::rust_connection::RustConnection;

        let (connection, screen) = RustConnection::connect(None)
            .map_err(|e| format!("Failed to connect to the X11 display: {e}"))?;
        let root = connection.setup().roots[screen].root;
        connection
            .xfixes_query_version(5, 0)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| format!("The X11 server does not support XFixes: {e}"))?;
        let clipboard = x11_atom(&connection, "CLIPBOARD")?;
        connection
            .xfixes_select_selection_input(
                root,
                clipboard,
                SelectionEventMask::SET_SELECTION_OWNER
                    | SelectionEventMask::SELECTION_WINDOW_DESTROY
                    | SelectionEventMask::SELECTION_CLIENT_CLOSE,
            )
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| format!("Failed to watch X11 clipboard owner changes: {e}"))?;
        Ok(Self {
            connection,
            clipboard,
            changes: 0,
        })
    }

    #[cfg(target_os = "linux")]
    fn run(self, mut handler: impl ClipboardHandler) -> anyhow::Result<()> {
        use x11rb::connection::Connection;
        use x11rb::protocol::Event;

        loop {
            let mut event = Some(self.connection.wait_for_event()?);
            let mut owner = x11rb::NONE;
            while let Some(next) = event {
                if let Event::XfixesSelectionNotify(change) = next {
                    if change.selection == self.clipboard {
                        owner = change.owner;
                    }
                }
                event = self.connection.poll_for_event()?;
            }
            if owner == x11rb::NONE {
                continue;
            }
            match handler.on_clipboard_change() {
                CallbackResult::Next => {}
                CallbackResult::Stop => return Ok(()),
                CallbackResult::StopWithError(error) => return Err(error.into()),
            }
        }
    }

    fn sequence(&mut self) -> Result<u64, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        use x11rb::protocol::Event;

        self.connection
            .get_input_focus()
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| format!("Lost the X11 connection: {e}"))?;
        while let Some(event) = self
            .connection
            .poll_for_event()
            .map_err(|e| format!("Lost the X11 connection: {e}"))?
        {
            if let Event::XfixesSelectionNotify(event) = event {
                if event.selection == self.clipboard {
                    self.changes += 1;
                }
            }
        }
        Ok(self.changes)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
static X11_SELECTION_WATCH: LazyLock<Mutex<Option<X11SelectionWatch>>> =
    LazyLock::new(Default::default);

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn x11_clipboard_sequence() -> Option<u64> {
    let mut watch = X11_SELECTION_WATCH.lock().unwrap();
    let result = match watch.as_mut() {
        Some(watch) => watch.sequence(),
        None => X11SelectionWatch::connect().and_then(|mut connected| {
            let sequence = connected.sequence()?;
            *watch = Some(connected);
            Ok(sequence)
        }),
    };
    match result {
        Ok(sequence) => Some(sequence),
        Err(e) => {
            log::warn!("Cannot track X11 clipboard changes: {e}");
            *watch = None;
            None
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn x11_atom(
    connection: &x11rb::rust_connection::RustConnection,
    name: &str,
) -> Result<u32, String> {
    use x11rb::protocol::xproto::ConnectionExt;

    Ok(connection
        .intern_atom(false, name.as_bytes())
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| format!("Failed to intern X11 atom {name}: {e}"))?
        .atom)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
struct X11ClipboardProbe<'a> {
    connection: &'a x11rb::rust_connection::RustConnection,
    window: u32,
    clipboard: u32,
    property: u32,
    incr: u32,
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl X11ClipboardProbe<'_> {
    fn read(
        &self,
        target: u32,
        target_name: &str,
    ) -> Result<x11rb::protocol::xproto::GetPropertyReply, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
        use x11rb::protocol::Event;

        const OWNER_TIMEOUT: Duration = Duration::from_secs(1);

        self.connection
            .convert_selection(
                self.window,
                self.clipboard,
                target,
                self.property,
                x11rb::CURRENT_TIME,
            )
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| format!("Failed to request X11 clipboard {target_name}: {e}"))?;

        let deadline = Instant::now() + OWNER_TIMEOUT;
        loop {
            let event = self
                .connection
                .poll_for_event()
                .map_err(|e| format!("Lost the X11 connection while reading the clipboard: {e}"))?;
            match event {
                Some(Event::SelectionNotify(event))
                    if event.requestor == self.window && event.target == target =>
                {
                    if event.property == x11rb::NONE {
                        return Err(format!(
                            "The X11 clipboard owner refused to provide {target_name}"
                        ));
                    }
                    let reply = self
                        .connection
                        .get_property(true, self.window, self.property, AtomEnum::ANY, 0, u32::MAX)
                        .map_err(|e| e.to_string())?
                        .reply()
                        .map_err(|e| format!("Failed to read X11 clipboard {target_name}: {e}"))?;
                    if reply.type_ == self.incr {
                        return Err(format!(
                            "The X11 clipboard owner sent {target_name} incrementally"
                        ));
                    }
                    return Ok(reply);
                }
                Some(_) => {}
                None if Instant::now() >= deadline => {
                    return Err(format!(
                        "Timed out waiting for the X11 clipboard owner to provide {target_name}"
                    ));
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }
}

static SAVED_APP_ICONS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

#[cfg(target_os = "macos")]
fn front_application() -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()
    })
}

#[cfg(target_os = "macos")]
fn application_identity(
    front: Option<&objc2_app_kit::NSRunningApplication>,
) -> [Option<String>; 2] {
    let Some(front) = front else {
        return [None, None];
    };
    [
        front.localizedName().map(|name| name.to_string()),
        front.bundleIdentifier().map(|id| id.to_string()),
    ]
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn pick_ignored_app(app: AppHandle) -> Result<Option<String>, String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSFileManager, NSString};
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_directory("/Applications")
            .add_filter("Application", &["app"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        if path.extension().is_none_or(|ext| ext != "app") || !path.is_dir() {
            return Err("Expected an application".into());
        }
        let path = NSString::from_str(path.to_str().ok_or("Invalid application path")?);
        let display = NSFileManager::defaultManager()
            .displayNameAtPath(&path)
            .to_string();
        let name = display.strip_suffix(".app").unwrap_or(&display);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
        save_app_icon(&app, name, render_app_icon(&icon));
        Ok(Some(name.to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub async fn pick_ignored_app() -> Result<Option<String>, String> {
    Err("App exclusions require macOS".into())
}

#[cfg(target_os = "macos")]
fn render_app_icon(icon: &objc2_app_kit::NSImage) -> Result<Vec<u8>, String> {
    use objc2::AllocAnyThread;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace,
        NSGraphicsContext,
    };
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};

    const SIZE: isize = 64;
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            SIZE,
            SIZE,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }
    .ok_or("无法创建应用图标位图")?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)
        .ok_or("无法创建应用图标绘制上下文")?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    icon.drawInRect_fromRect_operation_fraction(
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(SIZE as f64, SIZE as f64),
        ),
        NSRect::ZERO,
        NSCompositingOperation::SourceOver,
        1.0,
    );
    NSGraphicsContext::restoreGraphicsState_class();
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or("无法把应用图标编码为 PNG")?;
    Ok(png.to_vec())
}

fn save_app_icon(app_handle: &AppHandle, name: &str, icon: Result<Vec<u8>, String>) {
    let saved = icon.and_then(|png| {
        let state = app_handle.state::<AppState>();
        let storage = state.storage.lock().unwrap();
        storage.save_app_icon(name, &png).map_err(|e| e.to_string())
    });
    match saved {
        Ok(()) => {
            SAVED_APP_ICONS.lock().unwrap().insert(name.to_owned());
            app_handle.emit("app-icon-saved", name).ok();
        }
        Err(error) => log::error!("Failed to save the icon of {name}: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn windows_retries_privacy_past_five_attempts_and_stops_on_new_copy() {
        let elapsed = Cell::new(Duration::ZERO);
        let mut attempts = 0;
        let captured = read_clipboard_snapshot(
            || true,
            || {
                attempts += 1;
                if attempts <= 5 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(true)
            },
            || {
                Ok(Some(ClipboardSnapshot::Text {
                    text: "ready".into(),
                    html: None,
                }))
            },
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        );
        assert!(matches!(captured, Ok(Some(_))));
        assert_eq!(elapsed.get(), Duration::from_millis(50));
        let unchanged = Cell::new(true);
        let skipped = read_clipboard_snapshot(
            || unchanged.get(),
            || {
                assert!(unchanged.replace(false));
                Err(arboard::Error::ClipboardOccupied)
            },
            || panic!("read the next copy"),
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        );
        assert!(skipped.is_err());
    }

    #[test]
    fn windows_rechecks_sequence_and_privacy_after_either_read_is_busy() {
        let elapsed = Cell::new(Duration::ZERO);
        let checks = Cell::new(0);
        let mut reads = 0;
        let result = read_clipboard_snapshot(
            || checks.get() < 3,
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 1 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(true)
            },
            || {
                reads += 1;
                if reads == 1 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(Some(ClipboardSnapshot::Files(vec!["file".into()])))
            },
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        );
        assert!(result.is_err());
        assert_eq!((checks.get(), reads), (3, 2));
    }

    #[test]
    fn privacy_and_content_share_one_retry_deadline() {
        let elapsed = Cell::new(Duration::ZERO);
        let result = read_clipboard_snapshot(
            || true,
            || {
                if elapsed.get() < Duration::from_millis(100) {
                    Err(arboard::Error::ClipboardOccupied)
                } else {
                    Ok(true)
                }
            },
            || Err(arboard::Error::ClipboardOccupied),
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        );
        assert!(result.is_err());
        assert_eq!(elapsed.get(), Duration::from_millis(190));
    }

    #[test]
    fn reading_waits_until_every_item_is_written() {
        let mut shapes = [
            vec![3],
            vec![3],
            vec![1, 1],
            vec![1, 2],
            vec![1, 2],
            vec![1, 2],
            vec![1, 2],
            vec![1, 2],
            vec![1, 2],
        ]
        .into_iter();
        assert!(settled(
            || shapes.next().unwrap(),
            || true,
            |delay| assert_eq!(delay, Duration::from_millis(10))
        ));
        assert_eq!(shapes.next(), None);
        assert!(!settled(
            Vec::new,
            || true,
            |_| panic!("empty clipboard waited")
        ));
        let active = Cell::new(true);
        assert!(!settled(|| vec![1], || active.get(), |_| active.set(false)));
    }

    #[test]
    fn delayed_content_rechecks_privacy_after_the_snapshot() {
        let elapsed = Cell::new(Duration::ZERO);
        let ready = Cell::new(false);
        let mut rechecked = false;
        let snapshot = wait_for_clipboard_content(
            || {
                if elapsed.get() < Duration::from_millis(700) {
                    return Ok(None);
                }
                ready.set(true);
                Ok(Some(ClipboardSnapshot::Text {
                    text: "hello".into(),
                    html: None,
                }))
            },
            || {
                rechecked |= ready.get();
                true
            },
            || true,
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        )
        .unwrap();
        assert_eq!(elapsed.get(), Duration::from_millis(700));
        assert!(matches!(snapshot, ClipboardSnapshot::Text { text, .. } if text == "hello"));
        assert!(rechecked);
    }

    #[test]
    fn changed_sequence_stops_the_wait_before_reading_again() {
        let sequence = Cell::new(1);
        let result = wait_for_clipboard_content(
            || {
                assert_eq!(sequence.get(), 1);
                Ok(None)
            },
            || true,
            || sequence.get() == 1,
            || Duration::ZERO,
            |_| sequence.set(2),
        );
        assert!(result.is_none());
        assert_eq!(sequence.get(), 2);
    }

    #[test]
    fn empty_clipboard_stops_after_ten_seconds() {
        let elapsed = Cell::new(Duration::ZERO);
        let mut reads = 0;
        let result = wait_for_clipboard_content(
            || {
                reads += 1;
                Ok(None)
            },
            || true,
            || true,
            || elapsed.get(),
            |delay| {
                assert_eq!(delay, Duration::from_millis(100));
                elapsed.set(elapsed.get() + delay);
            },
        );
        assert!(result.is_none());
        assert_eq!(elapsed.get(), Duration::from_secs(10));
        assert_eq!(reads, 101);
    }

    #[test]
    fn first_read_checks_privacy_before_and_after_content() {
        assert!(!privacy_allows_capture(Err("unavailable".into())));
        for marked_at in [1, 2] {
            let mut checks = 0;
            let mut reads = 0;
            let result = wait_for_clipboard_content(
                || {
                    reads += 1;
                    Ok(Some(ClipboardSnapshot::Text {
                        text: "private".into(),
                        html: None,
                    }))
                },
                || {
                    checks += 1;
                    privacy_allows_capture(Ok(checks == marked_at))
                },
                || true,
                || Duration::ZERO,
                |_| {},
            );
            assert!(result.is_none());
            assert_eq!(checks, marked_at);
            assert_eq!(reads, marked_at - 1);
        }
    }

    #[test]
    fn occupied_clipboard_stops_format_fallback() {
        use arboard::Error::*;

        let mut failure = None;
        assert!(
            clipboard_format::<()>(Err(ContentNotAvailable), &mut failure)
                .unwrap()
                .is_none()
        );
        assert!(failure.is_none());
        assert!(matches!(
            clipboard_format::<()>(Err(ClipboardOccupied), &mut failure),
            Err(ClipboardOccupied)
        ));
        assert!(clipboard_format::<()>(Err(ConversionFailure), &mut failure)
            .unwrap()
            .is_none());
        assert!(matches!(failure, Some(ConversionFailure)));
    }

    #[test]
    fn exclusion_covers_both_ends_of_a_poll() {
        let ignored = vec!["com.secret".into(), "Vault".into()];
        let notes = [Some("Notes"), None];
        for secret in [[Some("Vault"), None], [None, Some("com.secret")]] {
            assert!(excluded(secret, notes, &ignored));
            assert!(excluded(notes, secret, &ignored));
        }
        assert!(!excluded(notes, notes, &ignored));
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    #[ignore = "needs an X11 display"]
    fn x11_sequence_counts_each_copy_from_the_same_owner() {
        let settle = || std::thread::sleep(std::time::Duration::from_millis(200));
        let mut clipboard = Clipboard::new().unwrap();
        let start = x11_clipboard_sequence().unwrap();
        clipboard.set_text("first").unwrap();
        settle();
        let first = x11_clipboard_sequence().unwrap();
        clipboard.set_text("second").unwrap();
        settle();
        let second = x11_clipboard_sequence().unwrap();
        assert!(start < first && first < second, "{start} {first} {second}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs an isolated X11 display"]
    fn x11_monitor_receives_a_copy_made_during_capture() {
        struct Copies(mpsc::Sender<String>);

        impl ClipboardHandler for Copies {
            fn on_clipboard_change(&mut self) -> CallbackResult {
                let mut clipboard = Clipboard::new().unwrap();
                let text = clipboard.get_text().unwrap();
                let first = text == "first";
                self.0.send(text).unwrap();
                if first {
                    clipboard.set_text("second").unwrap();
                    CallbackResult::Next
                } else {
                    CallbackResult::Stop
                }
            }
        }

        let mut clipboard = Clipboard::new().unwrap();
        let watch = X11SelectionWatch::connect().unwrap();
        let (sender, receiver) = mpsc::channel();
        let monitor = std::thread::spawn(move || watch.run(Copies(sender)).unwrap());
        clipboard.set_text("first").unwrap();
        for expected in ["first", "second"] {
            let text = receiver.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(text, expected);
        }
        monitor.join().unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn app_icon_renders_to_a_64px_png() {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::NSString;

        let icon = NSWorkspace::sharedWorkspace()
            .iconForFile(&NSString::from_str("/System/Applications/Calculator.app"));
        let png = render_app_icon(&icon).unwrap();
        let decoded = image::load_from_memory(&png).unwrap();
        assert_eq!((64, 64), (decoded.width(), decoded.height()));
        assert!(decoded.to_rgba8().pixels().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn oversized_image_is_downsampled_to_max_dimension() {
        let width = 2000;
        let height = 1000;
        let rgba_bytes = vec![200u8; width * height * 4];

        let processed = process_clipboard_image(width, height, rgba_bytes, 500).unwrap();
        let content = image::load_from_memory(&processed.content_png).unwrap();

        assert_eq!(500, content.width());
        assert_eq!(250, content.height());

        let thumbnail = image::load_from_memory(&processed.thumbnail_png).unwrap();
        assert!(thumbnail.width() <= 256 && thumbnail.height() <= 256);
    }

    #[test]
    fn small_image_is_not_resized_and_reuses_png_as_thumbnail() {
        let width = 100;
        let height = 50;
        let rgba_bytes = vec![5u8; width * height * 4];

        let processed = process_clipboard_image(width, height, rgba_bytes, 4096).unwrap();
        let content = image::load_from_memory(&processed.content_png).unwrap();

        assert_eq!(width as u32, content.width());
        assert_eq!(height as u32, content.height());
        assert_eq!(processed.content_png, processed.thumbnail_png);
    }

    #[test]
    fn max_image_dimension_zero_disables_downscaling() {
        let width = 3000;
        let height = 1;
        let rgba_bytes = vec![10u8; width * height * 4];

        let processed = process_clipboard_image(width, height, rgba_bytes, 0).unwrap();
        let content = image::load_from_memory(&processed.content_png).unwrap();

        assert_eq!(width as u32, content.width());
        assert_eq!(height as u32, content.height());
    }

    #[test]
    fn app_name_matches_ignore_list_is_case_insensitive() {
        let ignored = vec!["Safari".to_string(), "1Password".to_string()];

        assert!(app_name_matches_ignore_list("safari", &ignored));
        assert!(app_name_matches_ignore_list("SAFARI", &ignored));
        assert!(app_name_matches_ignore_list("1password", &ignored));
        assert!(!app_name_matches_ignore_list("Notes", &ignored));
        assert!(!app_name_matches_ignore_list("Safari", &[]));
    }

    #[test]
    fn snapshot_marker_matches_primary_content_and_ignores_html() {
        let paths = vec!["/a/b.txt".to_string(), "/c/d.png".to_string()];
        assert_eq!(
            CopyMarker::from_payload(ContentType::Files, encode_file_paths(&paths).as_bytes()),
            snapshot_marker(&ClipboardSnapshot::Files(paths.clone()))
        );

        let plain = snapshot_marker(&ClipboardSnapshot::Text {
            text: "hello".to_string(),
            html: None,
        });
        let rich = snapshot_marker(&ClipboardSnapshot::Text {
            text: "hello".to_string(),
            html: Some("<b>hello</b>".to_string()),
        });
        assert_eq!(CopyMarker::from_payload(ContentType::Text, b"hello"), plain);
        assert_eq!(plain, rich);

        let bytes = vec![1u8, 2, 3, 4];
        let image = ImageData {
            width: 1,
            height: 1,
            bytes: std::borrow::Cow::Owned(bytes.clone()),
        };
        assert_eq!(
            CopyMarker::from_normalized_image_parts(1, 1, &bytes),
            snapshot_marker(&ClipboardSnapshot::Image(image))
        );
    }

    #[test]
    fn external_recopies_after_a_self_write_reach_storage() {
        let marker = CopyMarker::from_payload(ContentType::Text, b"hello");
        let mut last = None;
        let mut dispatch = |rewrite, own, seq| {
            record_marker_and_decide_dispatch(&marker, &mut last, rewrite, own, seq)
        };
        assert!(!dispatch(false, true, Some(10)));
        assert!(!dispatch(false, true, Some(10)));
        assert!(dispatch(false, false, Some(11)));
        assert!(!dispatch(false, false, Some(11)));
        assert!(dispatch(false, false, Some(12)));
        assert!(dispatch(true, false, Some(12)));
        assert!(!dispatch(true, true, None));
        assert!(!dispatch(false, false, None));
    }

    #[test]
    fn secret_in_html_is_not_saved_with_safe_text() {
        let html = format!(
            "<a href=\"https://example.com/?id={}\">Open</a>",
            ["AKIA", "IOSFODNN7EXAMPLE"].concat()
        );
        let mut saved = None;
        capture_text(
            "Open",
            Some(html),
            None,
            None,
            1.0,
            &Settings::default(),
            |item| {
                saved = Some(item);
                true
            },
        );
        let saved = saved.unwrap();
        assert_eq!(saved.content, b"Open");
        assert!(saved.html.is_none());
    }

    #[test]
    fn rich_text_is_stripped_only_after_a_successful_save() {
        let html = "<b>hello</b>";
        for max_text_bytes in [5, 100] {
            let settings = Settings {
                paste_format: "globalPlain".into(),
                max_text_bytes,
                ..Settings::default()
            };
            for persisted in [false, true] {
                let rewrite = capture_text(
                    "hello",
                    Some(html.into()),
                    None,
                    None,
                    1.0,
                    &settings,
                    |item| {
                        assert_eq!(item.content, b"hello");
                        assert_eq!(
                            item.html.as_deref(),
                            (html.len() <= max_text_bytes).then_some(html)
                        );
                        persisted
                    },
                );
                assert_eq!(
                    rewrite,
                    persisted.then(|| LiveRewrite {
                        html: Some(html.into()),
                        text: "hello".into(),
                    })
                );
            }
        }
    }

    #[test]
    fn cleaned_links_are_saved_with_their_original_and_rewritten_after_saving() {
        let settings = Settings::default();
        let original = "https://a.com/?utm_source=x";
        for persisted in [false, true] {
            let rewrite = capture_text(
                original,
                Some("<a>link</a>".into()),
                Some("https://a.com/".into()),
                None,
                1.0,
                &settings,
                |item| {
                    assert_eq!(item.content, b"https://a.com/");
                    assert_eq!(item.original_text.as_deref(), Some(original));
                    assert_eq!(item.html, None);
                    persisted
                },
            );
            assert_eq!(
                rewrite,
                persisted.then(|| LiveRewrite {
                    html: Some("<a>link</a>".into()),
                    text: "https://a.com/".into(),
                })
            );
        }
        let untouched = capture_text(original, None, None, None, 1.0, &settings, |item| {
            assert_eq!(item.original_text, None);
            true
        });
        assert_eq!(untouched, None);
    }

    #[test]
    fn rejected_text_never_reaches_storage_or_clipboard_stripping() {
        let settings = Settings {
            paste_format: "globalPlain".into(),
            max_text_bytes: 20,
            skip_secrets: true,
            ..Settings::default()
        };
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        for text in [secret.as_str(), "ordinary text exceeding the size limit"] {
            assert_eq!(
                capture_text(
                    text,
                    Some("<b>private</b>".into()),
                    None,
                    None,
                    1.0,
                    &settings,
                    |_| { panic!("被过滤的内容不能进入存储") }
                ),
                None
            );
        }
    }
}
