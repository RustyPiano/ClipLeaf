use arboard::{Clipboard, ImageData};
use clipboard_master::{CallbackResult, ClipboardHandler, Master};
use image::{DynamicImage, ImageBuffer, RgbaImage};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::storage::{encode_file_paths, ClipItem, ContentType, CopyMarker};
use crate::{paste::CopyWrite, settings::Settings, AppState};

#[cfg(target_os = "macos")]
mod rtf;

const POLL_INTERVAL: Duration = Duration::from_millis(100);

struct Handler {
    app_handle: AppHandle,
    last_copied_by_us: Arc<Mutex<Option<CopyWrite>>>,
    last_marker: Option<(CopyMarker, Option<u64>)>,
    generation: u64,
    #[cfg(not(windows))]
    last_poll: std::cell::Cell<crate::sync::clipboard::Time>,
    #[cfg(target_os = "linux")]
    after_capture: std::cell::Cell<bool>,
    #[cfg(target_os = "macos")]
    front: std::cell::Cell<Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>>>,
}

pub(crate) struct ProcessedClipboardImage {
    pub(crate) content_png: Vec<u8>,
    pub(crate) thumbnail_png: Vec<u8>,
}

#[derive(Default)]
struct CaptureSource {
    app: Option<String>,
    url: Option<String>,
    concealed: bool,
    universal: bool,
    sequence: Option<u64>,
    detected_at: Option<f64>,
}

impl CaptureSource {
    fn timestamp(&self) -> f64 {
        self.detected_at
            .unwrap_or_else(crate::storage::current_timestamp)
    }

    #[cfg(not(windows))]
    fn from_clipboard(sequence: Option<u64>, settings: &Settings) -> Option<Self> {
        let mut source = Self {
            sequence,
            ..Default::default()
        };
        let marker = read_clipboard_metadata(&mut source);
        source.checked(marker, sequence, settings)
    }

    fn checked(
        mut self,
        marker: Result<bool, String>,
        sequence: Option<u64>,
        settings: &Settings,
    ) -> Option<Self> {
        let concealed = match marker {
            Ok(value) => value || sequence.is_none(),
            Err(error) => {
                log::warn!("Could not verify clipboard privacy markers: {error}");
                true
            }
        };
        if concealed && settings.ignore_concealed {
            return None;
        }
        self.concealed = concealed;
        self.url = self
            .url
            .filter(|url| !settings.skip_secrets || crate::secrets::detect_secret(url).is_none());
        Some(self)
    }

    fn local_only(&self, text: &str, cleaned: Option<&str>, settings: &Settings) -> Option<bool> {
        let secret = crate::secrets::contains_secret(text, cleaned);
        if secret && settings.skip_secrets {
            return None;
        }
        Some(self.concealed || secret)
    }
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

fn read_snapshot_once(
    clipboard: &mut Clipboard,
) -> Result<Option<ClipboardSnapshot>, arboard::Error> {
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
    clipboard: &mut Clipboard,
) -> Result<Option<ClipboardSnapshot>, &'static str> {
    let start = std::time::Instant::now();
    retry_occupied(
        || read_snapshot_once(clipboard),
        || start.elapsed(),
        std::thread::sleep,
    )
}

fn retry_occupied<T>(
    mut read: impl FnMut() -> Result<T, arboard::Error>,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> Result<T, &'static str> {
    loop {
        match read() {
            Err(arboard::Error::ClipboardOccupied) => {
                if elapsed() + Duration::from_millis(10) >= Duration::from_millis(200) {
                    log::error!("Clipboard read: ClipboardOccupied");
                    return Err("ClipboardOccupied");
                }
                wait(Duration::from_millis(10));
            }
            Err(error) => return Err(clipboard_error_kind(&error)),
            Ok(snapshot) => return Ok(snapshot),
        }
    }
}

#[cfg(any(windows, test))]
fn read_windows_capture(
    mut unchanged: impl FnMut() -> bool,
    mut metadata: impl FnMut() -> Result<Option<CaptureSource>, arboard::Error>,
    mut read: impl FnMut() -> Result<Option<ClipboardSnapshot>, arboard::Error>,
    elapsed: impl Fn() -> Duration,
    wait: impl FnMut(Duration),
) -> Option<(ClipboardSnapshot, CaptureSource)> {
    let capture = || {
        if !unchanged() {
            return Ok(None);
        }
        let Some(source) = metadata()? else {
            return Ok(None);
        };
        Ok(read()?
            .filter(|_| unchanged())
            .map(|snapshot| (snapshot, source)))
    };
    retry_occupied(capture, elapsed, wait).ok()?
}

#[cfg(any(target_os = "macos", test))]
fn wait_for_clipboard_content(
    wait_if_empty: bool,
    mut read: impl FnMut() -> Result<Option<ClipboardSnapshot>, &'static str>,
    mut metadata: impl FnMut() -> Option<CaptureSource>,
    mut unchanged: impl FnMut() -> bool,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> Option<(ClipboardSnapshot, CaptureSource)> {
    while unchanged() {
        metadata()?;
        if let Some(snapshot) = read().ok()? {
            let source = metadata()?;
            return unchanged().then_some((snapshot, source));
        }
        if !wait_if_empty {
            break;
        }
        let remaining = Duration::from_secs(10).saturating_sub(elapsed());
        if remaining.is_zero() {
            log::info!("Clipboard: no recordable format");
            break;
        }
        wait(remaining.min(POLL_INTERVAL));
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn settled(mut shape: impl FnMut() -> usize, mut wait: impl FnMut(Duration)) -> bool {
    let mut before = shape();
    let mut repeats = 0;
    while before > 0 && repeats < 5 {
        wait(Duration::from_millis(10));
        let after = shape();
        repeats = if after == before { repeats + 1 } else { 0 };
        before = after;
    }
    before > 0
}

#[cfg(target_os = "macos")]
fn pasteboard_shape() -> usize {
    objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSPasteboard::generalPasteboard()
            .pasteboardItems()
            .map_or(0, |items| {
                items.iter().map(|item| 1 + item.types().len()).sum()
            })
    })
}

pub(crate) fn current_in_history(state: &AppState, empty_only: bool) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    let empty = objc2_app_kit::NSPasteboard::generalPasteboard()
        .types()
        .is_some_and(|types| types.is_empty());
    #[cfg(windows)]
    let empty = unsafe {
        use windows::Win32::System::DataExchange::{
            CloseClipboard, CountClipboardFormats, OpenClipboard,
        };
        OpenClipboard(windows::Win32::Foundation::HWND(std::ptr::null_mut()))
            .map_err(|e| e.to_string())?;
        let empty = CountClipboardFormats() == 0;
        CloseClipboard().map_err(|e| e.to_string())?;
        empty
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let empty = {
        use x11rb::protocol::xproto::ConnectionExt;
        let watch = X11_SELECTION_WATCH.lock().unwrap();
        let watch = watch.as_ref().ok_or("Missing X11 sequence")?;
        let owner = watch
            .connection
            .get_selection_owner(watch.clipboard)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?
            .owner;
        owner == x11rb::NONE
    };
    if empty || empty_only {
        return Ok(empty);
    }
    let mut clipboard = Clipboard::new().map_err(|e| clipboard_error_kind(&e))?;
    let Some(snapshot) = read_clipboard_snapshot(&mut clipboard)? else {
        return Ok(false);
    };
    let marker = match snapshot {
        ClipboardSnapshot::Image(image) => {
            let processed = process_clipboard_image(
                image.width,
                image.height,
                image.bytes.into_owned(),
                state.settings.get().max_image_dimension,
            )?;
            CopyMarker::from_payload(ContentType::Image, &processed.content_png)
        }
        ClipboardSnapshot::Files(paths) => {
            CopyMarker::from_payload(ContentType::Files, encode_file_paths(&paths).as_bytes())
        }
        other => snapshot_marker(&other),
    };
    state
        .storage
        .lock()
        .unwrap()
        .matches_history(&marker, false)
        .map(|id| id.is_some())
        .map_err(|e| e.to_string())
}

pub(crate) fn current_text_marker() -> Option<CopyMarker> {
    let mut clipboard = Clipboard::new().ok()?;
    let snapshot = read_clipboard_snapshot(&mut clipboard).ok()??;
    matches!(snapshot, ClipboardSnapshot::Text { .. }).then(|| snapshot_marker(&snapshot))
}

fn snapshot_marker(snapshot: &ClipboardSnapshot) -> CopyMarker {
    match snapshot {
        ClipboardSnapshot::Files(paths) => crate::paste::file_marker(paths),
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
        #[cfg(target_os = "linux")]
        if self.after_capture.replace(false) {
            return POLL_INTERVAL;
        }
        #[cfg(not(windows))]
        self.last_poll.set(crate::sync::clipboard::Time::now());
        #[cfg(target_os = "macos")]
        self.remember_front_application();
        POLL_INTERVAL
    }

    fn on_clipboard_change(&mut self) -> CallbackResult {
        #[cfg(target_os = "macos")]
        let current = front_application();
        #[cfg(target_os = "macos")]
        let previous = self.front.replace(current.clone());
        #[cfg(windows)]
        let windows_windows = windows_clipboard_windows();
        let app_handle = &self.app_handle;
        let state = app_handle.state::<AppState>();
        let generation = state.capture_generation.load(Ordering::SeqCst);
        if self.generation != generation {
            self.last_marker = None;
            self.generation = generation;
        }
        let sequence = crate::paste::clipboard_sequence();
        let time = crate::sync::clipboard::Time::now();
        #[cfg(target_os = "macos")]
        let detected_at = crate::storage::current_timestamp();
        #[cfg(not(windows))]
        let earliest = self.last_poll.replace(time);
        #[cfg(target_os = "linux")]
        self.after_capture.set(true);
        #[cfg(windows)]
        let earliest = time;
        state.sync.tracker.observe(sequence, time, earliest);
        let settings = state.settings.get();
        if settings.capture_paused {
            return CallbackResult::Next;
        }
        #[cfg(target_os = "macos")]
        let [source_app, source_id] = application_identity(
            current
                .as_deref()
                .filter(|app| app.processIdentifier() != std::process::id() as i32),
        );
        #[cfg(target_os = "macos")]
        let is_excluded = excluded(
            application_identity(previous.as_deref())
                .each_ref()
                .map(Option::as_deref),
            [source_id.as_deref(), source_app.as_deref()],
            &settings.ignored_apps,
        );
        #[cfg(windows)]
        let windows_source = WindowsSource {
            owner: resolve_window_candidate(windows_windows.owner),
            foreground: resolve_window_candidate(windows_windows.foreground),
        };
        let mut clipboard = match Clipboard::new() {
            Ok(cb) => cb,
            Err(e) => {
                log::error!("Clipboard creation: {}", clipboard_error_kind(&e));
                return CallbackResult::Next;
            }
        };

        #[cfg(target_os = "macos")]
        let max_text_bytes = settings.max_text_bytes;
        #[cfg(target_os = "macos")]
        let mut settings = settings;
        #[cfg(target_os = "macos")]
        let Some((snapshot, mut source)) = wait_for_clipboard_content(
            !is_excluded,
            || {
                if !settled(pasteboard_shape, std::thread::sleep) {
                    return Ok(None);
                }
                let mut snapshot = read_clipboard_snapshot(&mut clipboard)?;
                if let Some(ClipboardSnapshot::Text { text, html }) = &mut snapshot {
                    if html.is_none() && !is_excluded {
                        *html = rtf::clipboard_html(text, max_text_bytes);
                    }
                }
                Ok(snapshot)
            },
            || {
                settings = state.settings.get();
                if settings.capture_paused {
                    return None;
                }
                CaptureSource::from_clipboard(sequence, &settings)
            },
            || {
                let poll = crate::sync::clipboard::Time::now();
                if sequence != crate::paste::clipboard_sequence()
                    || generation != state.capture_generation.load(Ordering::SeqCst)
                {
                    return false;
                }
                self.last_poll.set(poll);
                true
            },
            || time.mono.elapsed(),
            |delay| {
                self.remember_front_application();
                std::thread::sleep(delay);
            },
        ) else {
            return CallbackResult::Next;
        };
        #[cfg(target_os = "macos")]
        {
            source.detected_at = Some(detected_at);
        }
        #[cfg(windows)]
        let read_start = std::time::Instant::now();
        #[cfg(windows)]
        let Some((snapshot, mut source)) = read_windows_capture(
            || sequence == crate::paste::clipboard_sequence(),
            || read_windows_source(sequence, &settings),
            || read_snapshot_once(&mut clipboard),
            || read_start.elapsed(),
            std::thread::sleep,
        ) else {
            return CallbackResult::Next;
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let Some(mut source) = CaptureSource::from_clipboard(sequence, &settings) else {
            return CallbackResult::Next;
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let snapshot = match read_clipboard_snapshot(&mut clipboard) {
            Ok(Some(snapshot)) if sequence == crate::paste::clipboard_sequence() => snapshot,
            _ => return CallbackResult::Next,
        };
        let marker = snapshot_marker(&snapshot);

        let capture_rich_text = matches!(&snapshot, ClipboardSnapshot::Text { html: Some(_), .. })
            && settings.strips_rich_text_at_capture();
        let cleaned_text = match &snapshot {
            ClipboardSnapshot::Text { text, html } => {
                clean_captured_text(app_handle, text, html.is_some(), &settings)
            }
            _ => None,
        };
        let own = is_self_copied(&self.last_copied_by_us, &marker, sequence);
        if own {
            state.sync.tracker.self_write(sequence);
        }
        if !record_marker_and_decide_dispatch(
            &marker,
            &mut self.last_marker,
            capture_rich_text || cleaned_text.is_some(),
            own,
            sequence,
        ) {
            return CallbackResult::Next;
        }

        #[cfg(windows)]
        let selected_app = select_source_app(&windows_source.owner, &windows_source.foreground);
        #[cfg(windows)]
        let source_app = selected_app.map(|app| app.name.clone());
        #[cfg(not(any(target_os = "macos", windows)))]
        let (source_app, app_icon): (Option<String>, Option<Result<Vec<u8>, String>>) =
            (None, None);
        #[cfg(windows)]
        let is_excluded = excluded(
            windows_source.owner.terms(),
            windows_source.foreground.terms(),
            &settings.ignored_apps,
        );
        #[cfg(not(any(target_os = "macos", windows)))]
        let is_excluded = excluded([None, None], [None, None], &settings.ignored_apps);
        if is_excluded {
            log::debug!("Skipping clipboard change from an excluded application");
            return CallbackResult::Next;
        }
        #[cfg(target_os = "macos")]
        let app_icon = match (&source_app, current) {
            (Some(name), Some(front)) if !SAVED_APP_ICONS.lock().unwrap().contains(name) => {
                front.icon().map(|icon| render_app_icon(&icon))
            }
            _ => None,
        };
        #[cfg(windows)]
        let app_icon = selected_app.and_then(windows_app_icon);
        if let (Some(name), Some(icon)) = (&source_app, app_icon) {
            save_app_icon(app_handle, name, icon);
        }

        source.app = source_app;
        match snapshot {
            ClipboardSnapshot::Files(paths) => {
                process_files_change(app_handle, paths, source, &settings, generation)
            }
            ClipboardSnapshot::Text { text, html } => {
                let universal = source.universal;
                if let Some(rewrite) =
                    capture_text(&text, html, cleaned_text, source, &settings, |item| {
                        save_to_storage(app_handle, item, generation, sequence, universal)
                    })
                {
                    rewrite_live_text(app_handle, &text, rewrite, sequence);
                }
            }
            ClipboardSnapshot::Image(image) => process_image_change(
                app_handle,
                image,
                source,
                settings.max_image_dimension,
                generation,
            ),
        }

        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        crate::usage::record(&self.app_handle, crate::usage::Metric::CaptureFailed);
        log::error!("Clipboard error: {}", error);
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
        #[cfg(not(windows))]
        last_poll: std::cell::Cell::new(crate::sync::clipboard::Time::now()),
        #[cfg(target_os = "linux")]
        after_capture: std::cell::Cell::new(false),
        #[cfg(target_os = "macos")]
        front: std::cell::Cell::new(front_application()),
    };
    #[cfg(target_os = "linux")]
    if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("x11") {
        let watch = X11SelectionWatch::connect()?;
        std::thread::spawn(move || {
            let mut handler = handler();
            let result = watch.run(|earliest| {
                handler.last_poll.set(earliest);
                handler.on_clipboard_change()
            });
            if let Err(error) = result {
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
    } else {
        let next = state
            .last_copied_by_us
            .lock()
            .unwrap()
            .as_ref()
            .and_then(CopyWrite::sequence);
        state.sync.tracker.rewritten(sequence, next);
    }
}

fn process_files_change(
    app_handle: &AppHandle,
    paths: Vec<String>,
    source: CaptureSource,
    settings: &Settings,
    generation: u64,
) {
    let content = encode_file_paths(&paths);

    if content.len() > settings.max_text_bytes {
        log::info!(
            "Skipping files clip: {} bytes exceeds max_text_bytes ({})",
            content.len(),
            settings.max_text_bytes
        );
        return;
    }

    #[cfg(any(target_os = "macos", windows))]
    let written = crate::pocket::written_text(app_handle, &paths, settings.max_text_bytes);
    #[cfg(not(any(target_os = "macos", windows)))]
    let written: Option<String> = None;
    let Some(local_only) = source.local_only(&content, written.as_deref(), settings) else {
        return;
    };
    let timestamp = source.timestamp();
    log::info!("Files clipboard changed: {} path(s)", paths.len());
    let item = ClipItem {
        annotation: None,
        id: Uuid::new_v4().to_string(),
        content: content.into_bytes(),
        thumbnail: None,
        content_type: ContentType::Files,
        timestamp,
        copied_at: Some(timestamp),
        local_only: Some(local_only),
        source_url: source.url,
        is_pinned: false,
        pin_order: None,
        label: None,
        source_app: source.app,
        html: None,
        original_text: None,
    };
    save_to_storage(
        app_handle,
        item,
        generation,
        source.sequence,
        source.universal,
    );
}

fn process_image_change(
    app_handle: &AppHandle,
    image: ImageData<'static>,
    source: CaptureSource,
    max_image_dimension: u32,
    generation: u64,
) {
    let captured_at = source.timestamp();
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
                save_image(&app_handle, processed, source, captured_at, generation);
            }
            Err(e) => log::error!("Failed to process clipboard image: {}", e),
        }
    });
}

fn save_image(
    app: &AppHandle,
    processed: ProcessedClipboardImage,
    source: CaptureSource,
    captured_at: f64,
    generation: u64,
) -> bool {
    let item = ClipItem {
        annotation: None,
        id: Uuid::new_v4().to_string(),
        content: processed.content_png,
        thumbnail: Some(processed.thumbnail_png),
        content_type: ContentType::Image,
        timestamp: captured_at,
        copied_at: Some(captured_at),
        source_url: source.url,
        local_only: Some(source.concealed),
        is_pinned: false,
        pin_order: None,
        label: None,
        source_app: source.app,
        html: None,
        original_text: None,
    };
    save_to_storage(app, item, generation, source.sequence, source.universal)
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

fn save_to_storage(
    app_handle: &AppHandle,
    item: ClipItem,
    generation: u64,
    sequence: Option<u64>,
    universal: bool,
) -> bool {
    use crate::storage::FrontendClipItem;
    use crate::tray::update_tray_menu;

    let state = app_handle.state::<AppState>();
    let result = {
        let storage = state.storage.lock().unwrap();
        if generation != state.capture_generation.load(Ordering::SeqCst) {
            return false;
        }
        let max_history_items = state.settings.get().max_history_items;

        let insert = || {
            if universal && item.local_only == Some(false) {
                let marker = CopyMarker::from_payload(item.content_type.clone(), &item.content);
                if let Some(id) = storage.matches_history(&marker, true)? {
                    return Ok((Some(id), Vec::new()));
                }
            }
            storage.insert(&item, max_history_items)
        };
        insert()
            .and_then(|(existing_id, removed)| {
                emit_history_trimmed(app_handle, removed);
                let id = existing_id.as_deref().unwrap_or(&item.id);
                let preview = storage.get_preview_by_id(id)?;
                if let Some(sequence) = sequence.filter(|_| preview.is_some()) {
                    let author = if !universal
                        && item.content_type != ContentType::Files
                        && storage.is_paired()
                    {
                        storage.captured_stamp(id)?
                    } else {
                        None
                    };
                    state.sync.tracker.saved(sequence, id.to_owned(), author);
                }
                Ok(preview)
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
            if state.capture_failed.swap(false, Ordering::SeqCst) {
                let _ = app_handle.emit("capture-failed", false);
            }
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
            if !state.capture_failed.swap(true, Ordering::SeqCst) {
                let _ = app_handle.emit("capture-failed", true);
            }
            false
        }
    }
}

pub(crate) fn process_clipboard_image(
    width: usize,
    height: usize,
    rgba_bytes: Vec<u8>,
    max_image_dimension: u32,
) -> Result<ProcessedClipboardImage, String> {
    let image: RgbaImage = ImageBuffer::from_raw(width as u32, height as u32, rgba_bytes)
        .ok_or_else(|| "Invalid clipboard image buffer dimensions".to_string())?;
    let image = DynamicImage::ImageRgba8(image);
    let image = downscale_if_oversized(image, max_image_dimension);

    let content_png = encode_png(&image)?;
    let thumbnail_png = image_thumbnail(&image, &content_png)?;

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

pub(crate) fn image_thumbnail(image: &DynamicImage, content_png: &[u8]) -> Result<Vec<u8>, String> {
    const THUMBNAIL_SIZE: u32 = 256;
    if image.width() <= THUMBNAIL_SIZE && image.height() <= THUMBNAIL_SIZE {
        Ok(content_png.to_vec())
    } else {
        encode_png(&image.resize(
            THUMBNAIL_SIZE,
            THUMBNAIL_SIZE,
            image::imageops::FilterType::Lanczos3,
        ))
    }
}

pub(crate) fn encode_png(image: &DynamicImage) -> Result<Vec<u8>, String> {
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

pub(crate) fn can_record_own_copy(settings: &Settings) -> bool {
    !settings.capture_paused && !app_name_matches_ignore_list("ClipLeaf", &settings.ignored_apps)
}

#[tauri::command]
pub async fn copy_example(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    sample: Option<String>,
) -> Result<(), String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "Clipboard busy")?;
    let writer =
        crate::paste::ClipboardWriter::new(&state, Some(crate::window::QuickBarSession::opened()?));
    let generation = state.capture_generation.load(Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let settings = app.state::<AppState>().settings.get();
        if !can_record_own_copy(&settings) {
            return Err("Recording disabled".into());
        }
        let source = CaptureSource {
            app: Some("ClipLeaf".into()),
            ..Default::default()
        };
        let text = match sample.as_deref() {
            Some("image") => {
                let image =
                    image::load_from_memory(include_bytes!("../../src/assets/practice.jpg"))
                        .map_err(|error| error.to_string())?
                        .into_rgba8();
                let processed = process_clipboard_image(
                    image.width() as usize,
                    image.height() as usize,
                    image.as_raw().clone(),
                    settings.max_image_dimension,
                )?;
                writer.clip(crate::paste::PreparedClip::image(image), false)?;
                if !save_image(
                    &app,
                    processed,
                    source,
                    crate::storage::current_timestamp(),
                    generation,
                ) {
                    return Err("Failed to save sample".into());
                }
                return Ok(());
            }
            Some("address") if settings.locale == "zh-CN" => "北京市海淀区中关村大街 27 号 1105 室",
            Some("address") => "1105, 27 Zhongguancun Street, Haidian, Beijing",
            Some("link") => "https://developer.apple.com/",
            Some(_) => return Err("Unknown sample".into()),
            None if settings.locale == "zh-CN" => "这是我用 ClipLeaf 复制的第一段文字。",
            None => "This is my first clip in ClipLeaf.",
        };
        writer.text(text)?;
        let mut saved = false;
        capture_text(text, None, None, source, &settings, |item| {
            saved = save_to_storage(&app, item, generation, None, false);
            saved
        });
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
    source: CaptureSource,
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
    let local_only = source.local_only(text, cleaned_text.as_deref(), settings)?;
    let timestamp = source.timestamp();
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
        annotation: None,
        id: Uuid::new_v4().to_string(),
        content: cleaned_text.as_deref().unwrap_or(text).as_bytes().to_vec(),
        thumbnail: None,
        content_type: ContentType::Text,
        timestamp,
        copied_at: Some(timestamp),
        local_only: Some(local_only),
        source_url: source.url,
        is_pinned: false,
        pin_order: None,
        label: None,
        source_app: source.app,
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

fn excluded(previous: [Option<&str>; 2], current: [Option<&str>; 2], ignored: &[String]) -> bool {
    previous
        .into_iter()
        .chain(current)
        .flatten()
        .any(|id| app_name_matches_ignore_list(id, ignored))
}

pub(crate) fn app_name_matches_ignore_list(app_name: &str, ignored_apps: &[String]) -> bool {
    let app_name = app_name.to_lowercase();
    ignored_apps
        .iter()
        .any(|ignored| ignored.to_lowercase() == app_name)
}

fn source_url_from_bytes(bytes: &[u8]) -> Option<String> {
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    if bytes.len() > crate::links::MAX_SOURCE_URL_BYTES {
        return None;
    }
    let url = std::str::from_utf8(bytes).ok()?;
    crate::links::is_source_url(url).then(|| url.to_owned())
}

#[cfg(target_os = "macos")]
fn read_clipboard_metadata(source: &mut CaptureSource) -> Result<bool, String> {
    use objc2_app_kit::NSPasteboard;

    const IGNORED_PASTEBOARD_TYPES: &[&str] = &[
        "org.nspasteboard.ConcealedType",
        "org.nspasteboard.TransientType",
        "org.nspasteboard.AutoGeneratedType",
    ];

    let pasteboard = NSPasteboard::generalPasteboard();
    let types = pasteboard
        .types()
        .ok_or("Could not read pasteboard types")?;
    let mut sensitive = false;
    for kind in types.iter() {
        let name = kind.to_string();
        source.universal |= name == "com.apple.is-remote-clipboard";
        sensitive |= IGNORED_PASTEBOARD_TYPES.contains(&name.as_str());
        if name == "org.chromium.source-url" {
            source.url = pasteboard
                .dataForType(&kind)
                .filter(|data| data.len() <= crate::links::MAX_SOURCE_URL_BYTES + 1)
                .and_then(|data| source_url_from_bytes(&data.to_vec()));
        }
    }
    Ok(sensitive)
}

#[cfg(windows)]
fn read_windows_source(
    sequence: Option<u64>,
    settings: &Settings,
) -> Result<Option<CaptureSource>, arboard::Error> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};

    let mut source = CaptureSource {
        sequence,
        ..Default::default()
    };
    unsafe {
        OpenClipboard(HWND(std::ptr::null_mut())).map_err(|_| arboard::Error::ClipboardOccupied)?;
        let exclude = windows_clipboard_format("ExcludeClipboardContentFromMonitorProcessing");
        let include = windows_clipboard_format("CanIncludeInClipboardHistory");
        let marker = if exclude == 0 || include == 0 {
            Err("Failed to register clipboard privacy formats".into())
        } else if windows_clipboard_format_available(exclude) {
            Ok(true)
        } else if windows_clipboard_format_available(include) {
            windows_clipboard_data(include, |data| {
                let bytes = data.get(..4)?.try_into().ok()?;
                Some(u32::from_le_bytes(bytes) == 0)
            })
            .ok_or_else(|| "Could not read CanIncludeInClipboardHistory".to_string())
        } else {
            Ok(false)
        };

        source.url = windows_clipboard_data(
            windows_clipboard_format("Chromium internal source URL"),
            chromium_source_url,
        )
        .or_else(|| {
            windows_clipboard_data(windows_clipboard_format("HTML Format"), cf_html_source_url)
        });
        let closed = CloseClipboard().map_err(|e| format!("Failed to close clipboard: {e}"));
        Ok(source.checked(closed.and(marker), sequence, settings))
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
fn windows_clipboard_data<T>(format: u32, read: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::GetClipboardData;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        if format == 0 {
            return None;
        }
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > isize::MAX as usize {
            return None;
        }

        let data = GlobalLock(memory);
        if data.is_null() {
            return None;
        }

        let value = read(std::slice::from_raw_parts(data.cast::<u8>(), size));
        let _ = GlobalUnlock(memory);
        value
    }
}

#[cfg(any(target_os = "windows", test))]
fn chromium_source_url(data: &[u8]) -> Option<String> {
    let end = data
        .iter()
        .take(crate::links::MAX_SOURCE_URL_BYTES + 1)
        .position(|&byte| byte == 0)?;
    source_url_from_bytes(&data[..end])
}

#[cfg(any(target_os = "windows", test))]
fn cf_html_source_url(data: &[u8]) -> Option<String> {
    let header = &data[..data.len().min(crate::links::MAX_SOURCE_URL_BYTES + 1024)];
    for line in header.split_inclusive(|&byte| byte == b'\n') {
        if line.contains(&b'<') || !line.contains(&b':') {
            break;
        }
        if let Some(value) = line.strip_prefix(b"SourceURL:") {
            return source_url_from_bytes(value.strip_suffix(b"\n")?.trim_ascii());
        }
    }
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn read_clipboard_metadata(source: &mut CaptureSource) -> Result<bool, String> {
    thread_local! {
        static PROBE: std::cell::Cell<Option<X11ClipboardProbe>> = const { std::cell::Cell::new(None) };
    }
    let mut probe = match PROBE.take() {
        Some(probe) => probe,
        None => X11ClipboardProbe::connect()?,
    };
    let concealed = probe.metadata(source)?;
    PROBE.set(Some(probe));
    concealed.ok_or_else(|| "Could not read X11 clipboard privacy markers".into())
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
    fn run(
        self,
        mut on_change: impl FnMut(crate::sync::clipboard::Time) -> CallbackResult,
    ) -> anyhow::Result<()> {
        use crate::sync::clipboard::Time;
        use x11rb::connection::Connection;
        use x11rb::protocol::Event;

        let mut last_empty = Time::now();
        loop {
            let (mut event, earliest) = match self.connection.poll_for_event()? {
                Some(event) => (Some(event), last_empty),
                None => (Some(self.connection.wait_for_event()?), Time::now()),
            };
            let mut changed = false;
            while let Some(next) = event {
                changed |= matches!(
                    next,
                    Event::XfixesSelectionNotify(change) if change.selection == self.clipboard
                );
                last_empty = Time::now();
                event = self.connection.poll_for_event()?;
            }
            if !changed {
                continue;
            }
            match on_change(earliest) {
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
struct X11ClipboardProbe {
    connection: x11rb::rust_connection::RustConnection,
    screen: usize,
    window: u32,
    clipboard: u32,
    property: u32,
    incr: u32,
    targets: u32,
    password_hint: u32,
    source_url: u32,
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl X11ClipboardProbe {
    fn connect() -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        Ok(Self {
            window: Self::create_window(&connection, screen)?,
            clipboard: x11_atom(&connection, "CLIPBOARD")?,
            property: x11_atom(&connection, "CLIPLEAF_PRIVACY_MARKER")?,
            incr: x11_atom(&connection, "INCR")?,
            targets: x11_atom(&connection, "TARGETS")?,
            password_hint: x11_atom(&connection, "x-kde-passwordManagerHint")?,
            source_url: x11_atom(&connection, "chromium/x-source-url")?,
            connection,
            screen,
        })
    }

    fn create_window(
        connection: &x11rb::rust_connection::RustConnection,
        screen: usize,
    ) -> Result<u32, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, WindowClass};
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

        Ok(window)
    }

    fn metadata(&mut self, source: &mut CaptureSource) -> Result<Option<bool>, String> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;

        let owner = self
            .connection
            .get_selection_owner(self.clipboard)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?
            .owner;
        while self
            .connection
            .poll_for_event()
            .map_err(|e| e.to_string())?
            .is_some()
        {}
        if owner == x11rb::NONE {
            return Ok(Some(false));
        }

        let Some(targets) = self.read(self.targets, "TARGETS", u32::MAX)? else {
            return Ok(None);
        };
        if targets
            .value32()
            .is_some_and(|mut values| values.any(|target| target == self.source_url))
        {
            source.url = self
                .read(
                    self.source_url,
                    "chromium/x-source-url",
                    (crate::links::MAX_SOURCE_URL_BYTES / 4 + 1) as u32,
                )?
                .filter(|reply| reply.format == 8 && reply.bytes_after == 0)
                .and_then(|reply| source_url_from_bytes(&reply.value));
        }
        let mut atoms = targets.value32().ok_or("Invalid X11 TARGETS format")?;
        let has_password_hint = atoms.any(|target| target == self.password_hint);
        let concealed = if has_password_hint {
            let Some(hint) = self.read(self.password_hint, "x-kde-passwordManagerHint", 16)? else {
                return Ok(None);
            };
            if hint.format != 8 || hint.bytes_after != 0 {
                return Err("Invalid X11 password manager hint".into());
            }
            hint.value == b"secret"
        } else {
            false
        };
        Ok(Some(concealed))
    }

    fn read(
        &mut self,
        target: u32,
        target_name: &str,
        max_words: u32,
    ) -> Result<Option<x11rb::protocol::xproto::GetPropertyReply>, String> {
        use std::time::{Duration, Instant};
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
        while Instant::now() < deadline {
            let event = self
                .connection
                .poll_for_event()
                .map_err(|e| format!("Lost the X11 connection while reading the clipboard: {e}"))?;
            match event {
                Some(Event::SelectionNotify(event))
                    if event.requestor == self.window
                        && event.selection == self.clipboard
                        && event.target == target =>
                {
                    if event.property == x11rb::NONE {
                        break;
                    }
                    if event.property != self.property {
                        return Err("Unexpected X11 selection property".into());
                    }
                    let reply = self
                        .connection
                        .get_property(
                            true,
                            self.window,
                            self.property,
                            AtomEnum::ANY,
                            0,
                            max_words,
                        )
                        .map_err(|e| e.to_string())?
                        .reply()
                        .map_err(|e| format!("Failed to read X11 clipboard {target_name}: {e}"))?;
                    if reply.type_ == self.incr {
                        break;
                    }
                    if reply.bytes_after != 0 {
                        self.connection
                            .delete_property(self.window, self.property)
                            .map_err(|e| e.to_string())?
                            .check()
                            .map_err(|e| e.to_string())?;
                    }
                    return Ok(Some(reply));
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        let replacement = Self::create_window(&self.connection, self.screen)?;
        self.connection
            .destroy_window(self.window)
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| e.to_string())?;
        self.window = replacement;
        Ok(None)
    }
}

static SAVED_APP_ICONS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct WindowsApp {
    name: String,
    executable: Option<String>,
    path: std::path::PathBuf,
}

#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
enum AppCandidate {
    App(WindowsApp),
    SelfApp,
    Unavailable,
}

#[cfg(any(windows, test))]
impl AppCandidate {
    fn terms(&self) -> [Option<&str>; 2] {
        match self {
            AppCandidate::App(app) => [Some(&app.name), app.executable.as_deref()],
            _ => [None, None],
        }
    }
}

#[cfg(any(windows, test))]
fn select_source_app<'a>(
    owner: &'a AppCandidate,
    foreground: &'a AppCandidate,
) -> Option<&'a WindowsApp> {
    match (owner, foreground) {
        (AppCandidate::App(app), _) | (_, AppCandidate::App(app)) => Some(app),
        _ => None,
    }
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct WindowsWindows {
    owner: Option<windows::Win32::Foundation::HWND>,
    foreground: Option<windows::Win32::Foundation::HWND>,
}

#[cfg(windows)]
struct WindowsSource {
    owner: AppCandidate,
    foreground: AppCandidate,
}

#[cfg(windows)]
fn windows_clipboard_windows() -> WindowsWindows {
    use windows::Win32::System::DataExchange::GetClipboardOwner;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let owner = unsafe { GetClipboardOwner().ok() }.filter(|hwnd| !hwnd.is_invalid());
    let foreground = unsafe { GetForegroundWindow() };
    WindowsWindows {
        owner,
        foreground: (!foreground.is_invalid()).then_some(foreground),
    }
}

#[cfg(windows)]
fn resolve_window_candidate(hwnd: Option<windows::Win32::Foundation::HWND>) -> AppCandidate {
    use crate::window::target;

    let Some(hwnd) = hwnd else {
        return AppCandidate::Unavailable;
    };
    let pid = target::window_process_id(hwnd);
    if pid == 0 {
        return AppCandidate::Unavailable;
    }
    if pid == std::process::id() {
        return AppCandidate::SelfApp;
    }
    let process = match target::window_process(hwnd) {
        Ok(process) => process,
        Err(error) => {
            log::debug!("Could not read source application path: {error}");
            return AppCandidate::Unavailable;
        }
    };
    let Some(identity) = process.identity else {
        return AppCandidate::Unavailable;
    };
    let Some(name) = identity.name else {
        return AppCandidate::Unavailable;
    };
    AppCandidate::App(WindowsApp {
        name,
        executable: identity.executable,
        path: identity.path,
    })
}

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
pub async fn pick_ignored_app(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSFileManager, NSString};
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = crate::commands::settings_dialog(&window, |parent| {
            Ok(app
                .dialog()
                .file()
                .set_parent(parent)
                .set_directory("/Applications")
                .add_filter("Application", &["app"])
                .blocking_pick_file())
        })?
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

#[cfg(windows)]
#[tauri::command]
pub async fn pick_ignored_app(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let Some(file) = crate::commands::settings_dialog(&window, |parent| {
            Ok(app
                .dialog()
                .file()
                .set_parent(parent)
                .add_filter("Application", &["exe"])
                .blocking_pick_file())
        })?
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
            || !path.is_file()
        {
            return Err("Expected an application".into());
        }
        let name =
            crate::window::target::app_name_from_path(&path).ok_or("Missing application name")?;
        let icon = render_app_icon(&path);
        save_app_icon(&app, &name, icon);
        Ok(Some(name))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(any(target_os = "macos", windows)))]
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

#[cfg(windows)]
struct OwnedIcon(windows::Win32::UI::WindowsAndMessaging::HICON);

#[cfg(windows)]
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyIcon(self.0) };
        }
    }
}

#[cfg(windows)]
struct OwnedDc(windows::Win32::Graphics::Gdi::HDC);

#[cfg(windows)]
impl Drop for OwnedDc {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { windows::Win32::Graphics::Gdi::DeleteDC(self.0) };
        }
    }
}

#[cfg(windows)]
struct OwnedBitmap(windows::Win32::Graphics::Gdi::HBITMAP);

#[cfg(windows)]
impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { windows::Win32::Graphics::Gdi::DeleteObject(self.0) };
        }
    }
}

#[cfg(windows)]
struct SelectedBitmap {
    dc: windows::Win32::Graphics::Gdi::HDC,
    previous: windows::Win32::Graphics::Gdi::HGDIOBJ,
}

#[cfg(windows)]
impl Drop for SelectedBitmap {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Graphics::Gdi::SelectObject(self.dc, self.previous) };
    }
}

#[cfg(windows)]
fn render_app_icon(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use image::{DynamicImage, RgbaImage};
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, SelectObject, BITMAPINFO, BI_RGB, DIB_RGB_COLORS,
        HBRUSH, HDC,
    };
    use windows::Win32::UI::Shell::SHDefExtractIconW;
    use windows::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL, HICON};

    const SIZE: i32 = 64;
    let dc = OwnedDc(unsafe { CreateCompatibleDC(HDC::default()) });
    if dc.0.is_invalid() {
        return Err("Failed to create an icon device context".into());
    }
    let wide_path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut hicon = HICON::default();
    unsafe {
        SHDefExtractIconW(
            PCWSTR(wide_path.as_ptr()),
            0,
            0,
            Some(&mut hicon),
            None,
            (SIZE as u32) | ((SIZE as u32) << 16),
        )
    }
    .ok()
    .map_err(|error| format!("Failed to extract the application icon: {error}"))?;
    if hicon.is_invalid() {
        return Err("The application has no icon".into());
    }
    let icon = OwnedIcon(hicon);
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize =
        std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = SIZE;
    bmi.bmiHeader.biHeight = -SIZE;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;
    let mut bits = std::ptr::null_mut();
    let bitmap = OwnedBitmap(
        unsafe { CreateDIBSection(dc.0, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0) }
            .map_err(|error| format!("Failed to create an icon bitmap: {error}"))?,
    );
    if bits.is_null() {
        return Err("The icon bitmap has no pixel buffer".into());
    }
    let previous = unsafe { SelectObject(dc.0, bitmap.0) };
    if previous.is_invalid() {
        return Err("Failed to select the icon bitmap".into());
    }
    let _selected = SelectedBitmap { dc: dc.0, previous };
    unsafe {
        DrawIconEx(
            dc.0,
            0,
            0,
            icon.0,
            SIZE,
            SIZE,
            0,
            HBRUSH::default(),
            DI_NORMAL,
        )
    }
    .map_err(|error| format!("Failed to draw the application icon: {error}"))?;
    let pixels =
        unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), (SIZE * SIZE * 4) as usize) };
    let alpha_missing = pixels.chunks_exact(4).all(|pixel| pixel[3] == 0);
    let mut rgba = Vec::with_capacity(pixels.len());
    for pixel in pixels.chunks_exact(4) {
        let alpha = if alpha_missing { 255 } else { pixel[3] };
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], alpha]);
    }
    let image = RgbaImage::from_raw(SIZE as u32, SIZE as u32, rgba)
        .ok_or("Invalid application icon pixels")?;
    encode_png(&DynamicImage::ImageRgba8(image))
}

#[cfg(windows)]
static WINDOWS_APP_ICON_ATTEMPTS: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(Default::default);

#[cfg(windows)]
fn windows_app_icon(app: &WindowsApp) -> Option<Result<Vec<u8>, String>> {
    if SAVED_APP_ICONS.lock().unwrap().contains(&app.name) {
        return None;
    }
    if !WINDOWS_APP_ICON_ATTEMPTS
        .lock()
        .unwrap()
        .insert(app.name.clone())
    {
        return None;
    }
    Some(render_app_icon(&app.path))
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
        Err(error) => log::error!("Failed to save an application icon: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn windows_retries_privacy_past_five_attempts_and_stops_on_new_copy() {
        let elapsed = Cell::new(Duration::ZERO);
        let clock = || elapsed.get();
        let wait = |delay| elapsed.set(elapsed.get() + delay);
        let mut attempts = 0;
        let captured = read_windows_capture(
            || true,
            || {
                attempts += 1;
                if attempts <= 5 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(Some(CaptureSource::default()))
            },
            || {
                Ok(Some(ClipboardSnapshot::Text {
                    text: "ready".into(),
                    html: None,
                }))
            },
            clock,
            wait,
        );
        assert!(captured.is_some());
        let unchanged = Cell::new(true);
        let skipped = read_windows_capture(
            || unchanged.get(),
            || {
                assert!(unchanged.replace(false));
                Err(arboard::Error::ClipboardOccupied)
            },
            || panic!("read the next copy"),
            clock,
            wait,
        );
        assert!(skipped.is_none());
    }

    #[test]
    fn windows_rechecks_sequence_and_privacy_after_either_read_is_busy() {
        let checks = Cell::new(0);
        let mut reads = 0;
        let result = read_windows_capture(
            || checks.get() < 3,
            || {
                checks.set(checks.get() + 1);
                if checks.get() == 1 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(Some(CaptureSource::default()))
            },
            || {
                reads += 1;
                if reads == 1 {
                    return Err(arboard::Error::ClipboardOccupied);
                }
                Ok(Some(ClipboardSnapshot::Files(vec!["file".into()])))
            },
            || Duration::ZERO,
            |_| {},
        );
        assert!(result.is_none());
        assert_eq!((checks.get(), reads), (3, 2));
    }

    #[test]
    fn reading_waits_until_every_item_is_written() {
        let mut shapes = [2, 2, 2, 4, 4, 4, 4, 4, 4].into_iter();
        assert!(settled(|| shapes.next().unwrap(), |_| {}));
        assert_eq!(shapes.next(), None);
        assert!(!settled(|| 0, |_| panic!("empty clipboard waited")));
    }

    #[test]
    fn delayed_content_uses_metadata_read_after_the_snapshot() {
        let elapsed = Cell::new(Duration::ZERO);
        let ready = Cell::new(false);
        let (snapshot, source) = wait_for_clipboard_content(
            true,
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
                Some(CaptureSource {
                    url: ready.get().then(|| "https://example.org/".into()),
                    ..Default::default()
                })
            },
            || true,
            || elapsed.get(),
            |delay| elapsed.set(elapsed.get() + delay),
        )
        .unwrap();
        assert_eq!(elapsed.get(), Duration::from_millis(700));
        assert!(matches!(snapshot, ClipboardSnapshot::Text { text, .. } if text == "hello"));
        assert_eq!(source.url.as_deref(), Some("https://example.org/"));
    }

    #[test]
    fn changed_sequence_stops_the_wait_before_reading_again() {
        let sequence = Cell::new(1);
        let result = wait_for_clipboard_content(
            true,
            || {
                assert_eq!(sequence.get(), 1);
                Ok(None)
            },
            || Some(CaptureSource::default()),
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
            true,
            || {
                reads += 1;
                Ok(None)
            },
            || Some(CaptureSource::default()),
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
        let settings = Settings::default();
        for marked_at in [1, 2] {
            let mut checks = 0;
            let mut reads = 0;
            let result = wait_for_clipboard_content(
                true,
                || {
                    reads += 1;
                    Ok(Some(ClipboardSnapshot::Text {
                        text: "private".into(),
                        html: None,
                    }))
                },
                || {
                    checks += 1;
                    CaptureSource::default().checked(Ok(checks == marked_at), Some(1), &settings)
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

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn wait_for_x11_copy(previous: u64) -> u64 {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let sequence = x11_clipboard_sequence().unwrap();
            if sequence > previous {
                return sequence;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "X11 sequence stayed at {previous}"
            );
            std::thread::yield_now();
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    #[ignore = "needs an X11 display"]
    fn x11_sequence_counts_each_copy_from_the_same_owner() {
        let mut clipboard = Clipboard::new().unwrap();
        let start = x11_clipboard_sequence().unwrap();
        clipboard.set_text("first").unwrap();
        let first = wait_for_x11_copy(start);
        clipboard.set_text("second").unwrap();
        wait_for_x11_copy(first);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs an isolated X11 display"]
    fn x11_monitor_receives_a_copy_made_during_capture() {
        let mut clipboard = Clipboard::new().unwrap();
        let watch = X11SelectionWatch::connect().unwrap();
        let (sender, receiver) = mpsc::channel();
        let monitor = std::thread::spawn(move || {
            let mut handled = None;
            watch
                .run(|earliest| {
                    let started = std::time::Instant::now();
                    let mut clipboard = Clipboard::new().unwrap();
                    let text = clipboard.get_text().unwrap();
                    sender.send(text).unwrap();
                    if let Some(first) = handled {
                        assert!(earliest.mono <= first);
                        return CallbackResult::Stop;
                    }
                    handled = Some(started);
                    let first = x11_clipboard_sequence().unwrap();
                    clipboard.set_text("second").unwrap();
                    wait_for_x11_copy(first);
                    CallbackResult::Next
                })
                .unwrap()
        });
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
    fn exclusion_covers_both_ends_of_a_poll() {
        let ignored = vec!["com.secret".into(), "Vault".into()];
        let notes = [Some("Notes"), None];
        for secret in [[Some("Vault"), None], [None, Some("com.secret")]] {
            assert!(excluded(secret, notes, &ignored));
            assert!(excluded(notes, secret, &ignored));
        }
        assert!(!excluded(notes, notes, &ignored));
    }

    fn windows_candidate(name: &str, executable: Option<&str>, path: &str) -> AppCandidate {
        AppCandidate::App(WindowsApp {
            name: name.into(),
            executable: executable.map(str::to_owned),
            path: std::path::PathBuf::from(path),
        })
    }

    #[test]
    fn windows_source_selection_prefers_owner_then_foreground() {
        let owner = windows_candidate("Owner", Some("Owner.exe"), r"C:\Owner.exe");
        let foreground =
            windows_candidate("Foreground", Some("Foreground.exe"), r"C:\Foreground.exe");
        let self_app = AppCandidate::SelfApp;
        let unavailable = AppCandidate::Unavailable;
        for (owner, foreground, expected) in [
            (&owner, &foreground, Some("Owner")),
            (&self_app, &foreground, Some("Foreground")),
            (&unavailable, &foreground, Some("Foreground")),
            (&self_app, &self_app, None),
            (&self_app, &unavailable, None),
            (&unavailable, &self_app, None),
            (&unavailable, &unavailable, None),
        ] {
            assert_eq!(
                select_source_app(owner, foreground).map(|app| app.name.as_str()),
                expected
            );
        }
    }

    #[test]
    fn windows_exclusion_checks_owner_and_foreground_names_and_executables() {
        let ignored = vec!["keepass.EXE".into(), "vault".into()];
        let notes = windows_candidate("Notes", Some("Notes.exe"), r"C:\Notes.exe");
        let keepass = windows_candidate("KeePass", Some("KeePass.exe"), r"C:\KeePass.exe");
        let vault = windows_candidate("Vault", Some("Vault.exe"), r"C:\Vault.exe");
        assert!(excluded(keepass.terms(), notes.terms(), &ignored));
        assert!(excluded(notes.terms(), keepass.terms(), &ignored));
        assert!(excluded(vault.terms(), notes.terms(), &ignored));
        assert!(excluded(notes.terms(), vault.terms(), &ignored));
        assert!(!excluded(notes.terms(), notes.terms(), &ignored));
        assert!(!excluded(
            AppCandidate::SelfApp.terms(),
            AppCandidate::Unavailable.terms(),
            &ignored,
        ));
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
    fn source_urls_are_bounded_http_links() {
        assert_eq!(
            source_url_from_bytes(b"https://example.org/a\0").as_deref(),
            Some("https://example.org/a")
        );
        assert!(source_url_from_bytes(b"http://example.org/").is_some());
        for invalid in [
            "file:///private",
            "javascript:void(0)",
            "https://",
            "https://example.org/\na",
        ] {
            assert!(source_url_from_bytes(invalid.as_bytes()).is_none());
        }
        let oversized = format!(
            "https://example.org/{}",
            "x".repeat(crate::links::MAX_SOURCE_URL_BYTES)
        );
        assert!(source_url_from_bytes(oversized.as_bytes()).is_none());
    }

    #[test]
    fn windows_source_urls_stop_at_nul_or_the_end_of_the_header() {
        assert_eq!(
            chromium_source_url("https://example.org/中文\0padding".as_bytes()).as_deref(),
            Some("https://example.org/中文")
        );
        assert!(chromium_source_url(b"https://example.org/").is_none());
        let data =
            b"Version:1.0\r\nStartHTML:-1\r\nSourceURL:https://example.org/?q=a:b\r\n<html>\xff";
        assert_eq!(
            cf_html_source_url(data).as_deref(),
            Some("https://example.org/?q=a:b")
        );
        assert!(
            cf_html_source_url(b"Version:1.0\n<html>\nSourceURL:https://fake.org/\n").is_none()
        );
        assert!(cf_html_source_url(b"SourceURL:file:///x\n").is_none());
    }

    #[test]
    fn privacy_checks_are_independent_of_filters() {
        let settings = Settings {
            ignore_concealed: false,
            skip_secrets: false,
            ..Settings::default()
        };
        for (marker, sequence) in [
            (Ok(true), Some(1)),
            (Err("unreadable".into()), Some(1)),
            (Ok(false), None),
        ] {
            assert!(CaptureSource::default()
                .checked(marker.clone(), sequence, &Settings::default())
                .is_none());
            let source = CaptureSource::default()
                .checked(marker, sequence, &settings)
                .unwrap();
            assert_eq!(source.local_only("safe", None, &settings), Some(true));
        }
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        for (text, cleaned) in [
            (secret.as_str(), None),
            ("Open", Some(secret.clone())),
            (secret.as_str(), Some("Open".into())),
        ] {
            capture_text(
                text,
                None,
                cleaned.clone(),
                CaptureSource::default(),
                &Settings::default(),
                |_| panic!("secret reached storage"),
            );
            let mut saved = None;
            capture_text(
                text,
                None,
                cleaned,
                CaptureSource::default(),
                &settings,
                |item| {
                    saved = Some(item);
                    true
                },
            );
            let saved = saved.unwrap();
            assert_eq!(saved.local_only, Some(true));
            assert_eq!(saved.copied_at, Some(saved.timestamp));
        }
    }

    #[test]
    fn html_and_source_url_are_filtered_independently_of_the_body() {
        let secret = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let signed_url = format!("https://example.org/?id={secret}");
        let signed_html = format!(r#"<a href="{signed_url}">Open</a>"#);
        for skip_secrets in [true, false] {
            let settings = Settings {
                skip_secrets,
                ..Settings::default()
            };
            for (html_secret, url_secret) in
                [(true, false), (false, true), (true, true), (false, false)]
            {
                let html = if html_secret {
                    signed_html.as_str()
                } else {
                    "<b>Open</b>"
                };
                let url = if url_secret {
                    signed_url.as_str()
                } else {
                    "https://example.org/"
                };
                let source = CaptureSource {
                    url: Some(url.into()),
                    ..Default::default()
                }
                .checked(Ok(false), Some(1), &settings)
                .unwrap();
                let mut saved = None;
                capture_text("Open", Some(html.into()), None, source, &settings, |item| {
                    saved = Some(item);
                    true
                });
                let saved = saved.unwrap();
                assert_eq!(saved.content, b"Open");
                assert_eq!(saved.local_only, Some(false));
                assert_eq!(
                    saved.html.as_deref(),
                    (!skip_secrets || !html_secret).then_some(html)
                );
                assert_eq!(
                    saved.source_url.as_deref(),
                    (!skip_secrets || !url_secret).then_some(url)
                );
            }
        }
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
                    CaptureSource::default(),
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
                CaptureSource::default(),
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
        let untouched = capture_text(
            original,
            None,
            None,
            CaptureSource::default(),
            &settings,
            |item| {
                assert_eq!(item.original_text, None);
                true
            },
        );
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
                    CaptureSource::default(),
                    &settings,
                    |_| { panic!("被过滤的内容不能进入存储") }
                ),
                None
            );
        }
    }
}
