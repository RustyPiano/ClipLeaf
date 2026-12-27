#[cfg(target_os = "macos")]
use crate::accessibility::PasteRoute;
#[cfg(any(target_os = "macos", windows))]
use std::thread;
use std::{
    borrow::Cow,
    sync::Mutex,
    time::{Duration, Instant},
};

use arboard::{Clipboard, ImageData};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings as EnigoSettings,
};
use image::GenericImageView;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    storage::{
        encode_file_paths, join_file_paths, split_file_paths, ClipItem, ContentType, CopyMarker,
    },
    tray::update_tray_menu,
    AppState,
};

const MAX_MERGE_BYTES: usize = 50_000_000;

const COPY_MARKER_TTL: Duration = Duration::from_secs(2);

pub(crate) struct CopyWrite {
    marker: CopyMarker,
    written_at: Option<Instant>,
    sequence: Option<u64>,
}

impl CopyWrite {
    pub(crate) fn matches(&self, marker: &CopyMarker, sequence: Option<u64>) -> bool {
        self.marker == *marker
            && match (self.sequence, sequence) {
                (Some(written), Some(current)) => written == current,
                _ => self
                    .written_at
                    .is_none_or(|at| at.elapsed() < COPY_MARKER_TTL),
            }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteMode {
    Default,
    Opposite,
    Copy,
}

impl TryFrom<&str> for PasteMode {
    type Error = String;

    fn try_from(mode: &str) -> Result<Self, Self::Error> {
        match mode {
            "default" => Ok(Self::Default),
            "opposite" => Ok(Self::Opposite),
            "copy" => Ok(Self::Copy),
            _ => Err(format!(
                "Invalid paste mode '{mode}'. Expected 'default', 'opposite', or 'copy'."
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UseOutcome {
    Copied,
    PasteRequested,
    CopiedOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClipAction {
    Single,
    Next(Option<isize>),
    Merge,
    JoinLines,
    CleanLinks,
    Original,
    WithoutLocation,
}

impl TryFrom<&str> for ClipAction {
    type Error = String;

    fn try_from(action: &str) -> Result<Self, Self::Error> {
        match action {
            "copy" => Ok(Self::Single),
            "joinLines" => Ok(Self::JoinLines),
            "cleanLinks" => Ok(Self::CleanLinks),
            "original" => Ok(Self::Original),
            "withoutLocation" => Ok(Self::WithoutLocation),
            _ => Err(format!("Invalid copy action '{action}'")),
        }
    }
}

pub struct UseRequest {
    pub ids: Vec<String>,
    pub mode: String,
    pub plain: bool,
    pub action: ClipAction,
    pub hide: bool,
}

pub async fn use_clips(
    app: &AppHandle,
    state: &AppState,
    request: UseRequest,
) -> Result<UseOutcome, String> {
    let UseRequest {
        ids,
        mode,
        plain,
        action,
        hide,
    } = request;
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    let mode = PasteMode::try_from(mode.as_str())?;
    let (simulate, foreground) = if let ClipAction::Next(target) = action {
        if !state.sequence.active() || crate::window::active_paste_target(app)? != target {
            return Err("Paste target changed".into());
        }
        (true, target)
    } else {
        (
            should_simulate_paste(mode, state.settings.get().auto_paste),
            *state.quickbar_foreground_window.lock().unwrap(),
        )
    };
    if ids.is_empty() || ids.len() > 10_000 {
        return Err("Select between 1 and 10000 clips".to_string());
    }
    let storage = state.storage.clone();
    let mut items = tauri::async_runtime::spawn_blocking(move || {
        let storage = storage.lock().unwrap();
        let mut remaining = MAX_MERGE_BYTES;
        ids.iter()
            .map(|id| {
                let item = (if action == ClipAction::Merge {
                    storage.get_for_merge(id, remaining)
                } else {
                    storage.get_by_id(id)
                })
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Clip not found".to_string())?;
                if action == ClipAction::Merge {
                    remaining -= item.content.len();
                }
                Ok::<_, String>(item)
            })
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|e| e.to_string())??;

    let marker = state.last_copied_by_us.clone();
    let image = simulate && items.len() == 1 && items[0].content_type == ContentType::Image;
    let rules = state.link_rules.lock().unwrap().clone();
    let cache_dir = if action == ClipAction::WithoutLocation {
        Some(
            app.path()
                .app_cache_dir()
                .map_err(|e| format!("Failed to resolve the cache directory: {e}"))?,
        )
    } else {
        None
    };
    let ids = tauri::async_runtime::spawn_blocking(move || {
        if action == ClipAction::Merge {
            items.retain(|item| item.content_type != ContentType::Image);
            if items.is_empty() {
                return Err("Merge paste had no text or file clips to merge".into());
            }
            let merged = merge_clip_texts(
                items
                    .iter()
                    .map(|item| (&item.content_type, item.content.as_slice())),
            )?;
            write_plain_text_to_system_clipboard(&merged, &marker)?;
        } else {
            if items.len() != 1 {
                return Err("A single copy requires exactly one clip".into());
            }
            let item = &items[0];
            match action {
                ClipAction::JoinLines => {
                    let text = clip_text(item)?;
                    write_plain_text_to_system_clipboard(&join_wrapped_lines(text), &marker)?;
                }
                ClipAction::CleanLinks => {
                    let text = clip_text(item)?;
                    let cleaned = rules.clean_shared_text(text);
                    if cleaned == text {
                        return Err("This clip has no tracking parameters to remove".into());
                    }
                    write_plain_text_to_system_clipboard(&cleaned, &marker)?;
                }
                ClipAction::Original => {
                    clip_text(item)?;
                    let original = item
                        .original_text
                        .as_deref()
                        .ok_or("This clip has no original text before link cleaning")?;
                    write_plain_text_to_system_clipboard(original, &marker)?;
                }
                ClipAction::WithoutLocation => {
                    if item.content_type != ContentType::Files {
                        return Err("Only file clips can be copied without location data".into());
                    }
                    let paths = split_file_paths(&String::from_utf8_lossy(&item.content));
                    let cache_dir =
                        cache_dir.expect("the cache directory is resolved for photo copies");
                    let copies = crate::photos::copies_without_location(&paths, &cache_dir)?;
                    with_write_clipboard(|clipboard| write_file_paths(clipboard, copies, &marker))?;
                }
                ClipAction::Single | ClipAction::Merge | ClipAction::Next(_) => {
                    write_clip_to_system_clipboard(item, &marker, plain)?;
                }
            }
        }
        Ok::<_, String>(items.into_iter().map(|item| item.id).collect::<Vec<_>>())
    })
    .await
    .map_err(|error| error.to_string())??;

    let outcome = finish_copy(app, state, simulate, hide, foreground).await;
    if image && outcome == UseOutcome::PasteRequested {
        crate::usage::record(app, crate::usage::Metric::ImagePaste);
    }
    let storage = state.storage.clone();
    let timestamp = crate::storage::current_timestamp();
    match tauri::async_runtime::spawn_blocking(move || {
        storage
            .lock()
            .unwrap()
            .touch_timestamps(&ids, timestamp)
            .map_err(|e| e.to_string())
    })
    .await
    {
        Ok(Ok(())) => {
            if !matches!(action, ClipAction::Next(_)) {
                let _ = app.emit("clips-used", ());
            }
        }
        result => log::warn!("Copied content, but failed to update recent history: {result:?}"),
    }
    update_tray_menu(app);
    Ok(outcome)
}

pub async fn use_draft(
    app: &AppHandle,
    state: &AppState,
    text: String,
) -> Result<UseOutcome, String> {
    if text.trim().is_empty() {
        return Err("Content cannot be empty".into());
    }
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    let foreground = *state.quickbar_foreground_window.lock().unwrap();
    let simulate = state.settings.get().auto_paste;
    let marker = state.last_copied_by_us.clone();
    tauri::async_runtime::spawn_blocking(move || {
        write_plain_text_to_system_clipboard(&text, &marker)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(finish_copy(app, state, simulate, true, foreground).await)
}

async fn finish_copy(
    app: &AppHandle,
    state: &AppState,
    simulate: bool,
    hide: bool,
    foreground: Option<isize>,
) -> UseOutcome {
    #[cfg(target_os = "macos")]
    let route = simulate.then(|| crate::accessibility::paste_route(foreground));
    let foreground_store = state.quickbar_foreground_window.clone();
    let action = async {
        if hide && !simulate {
            let app_for_hide = app.clone();
            let store_for_hide = foreground_store.clone();
            crate::window::run_action_on_main_thread(app, "hide_quickbar_and_restore", move || {
                crate::window::hide_quickbar_and_restore(&app_for_hide, &store_for_hide)
            })
            .map_err(|e| format!("Failed to hide QuickBar after copy: {e}"))?;
            return Ok(());
        }
        if hide {
            let app_for_hide = app.clone();
            crate::window::run_action_on_main_thread(app, "hide_quickbar", move || {
                crate::window::hide_quickbar(&app_for_hide)
            })
            .map_err(|e| format!("Failed to hide QuickBar before paste: {e}"))?;
        }
        if simulate {
            #[cfg(target_os = "macos")]
            if route == Some(PasteRoute::Denied) {
                return Err("Accessibility permission missing for paste target".into());
            }
            if !hide {
                if !state.sequence.active()
                    || crate::window::active_paste_target(app)? != foreground
                {
                    return Err("Paste target changed".into());
                }
                return paste_sequence_step(app, foreground);
            }
            #[cfg(target_os = "macos")]
            let result = simulate_paste(app, foreground, route == Some(PasteRoute::Target)).await;
            #[cfg(not(target_os = "macos"))]
            let result = simulate_paste(app, foreground).await;
            if result.is_err()
                && crate::accessibility::is_trusted()
                && crate::window::ensure_quickbar_hidden(app).is_ok()
            {
                let app_for_restore = app.clone();
                let store_for_restore = foreground_store.clone();
                if let Err(restore_error) = crate::window::run_action_on_main_thread(
                    app,
                    "restore_after_paste_failure",
                    move || {
                        crate::window::hide_quickbar_and_restore(
                            &app_for_restore,
                            &store_for_restore,
                        )
                    },
                ) {
                    log::debug!(
                        "Could not restore previous app after paste failure: {restore_error}"
                    );
                }
            }
            result
        } else {
            Ok(())
        }
    }
    .await;
    let outcome = use_outcome(simulate, action);
    crate::usage::used(app, outcome, !state.sequence.active());
    #[cfg(target_os = "macos")]
    if outcome == UseOutcome::CopiedOnly && route == Some(PasteRoute::Denied) {
        crate::usage::record(app, crate::usage::Metric::PermissionFailed);
        crate::accessibility::guide_reauthorization(app);
        return outcome;
    }
    if outcome == UseOutcome::CopiedOnly && crate::accessibility::is_trusted() {
        use tauri_plugin_notification::NotificationExt;
        let chinese = state.settings.get().locale == "zh-CN";
        let _ = app
            .notification()
            .builder()
            .title("ClipLeaf")
            .body(if chinese {
                "已复制，请在目标应用手动粘贴。"
            } else {
                "Copied. Paste manually in the target app."
            })
            .show();
    }

    outcome
}

fn use_outcome(simulate: bool, action: Result<(), String>) -> UseOutcome {
    if let Err(error) = &action {
        log::warn!("Content was copied but could not be pasted: {error}");
    }
    match (simulate, action) {
        (false, _) => UseOutcome::Copied,
        (true, Ok(())) => UseOutcome::PasteRequested,
        (true, Err(_)) => UseOutcome::CopiedOnly,
    }
}

fn join_wrapped_lines(text: &str) -> String {
    static BREAKS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?:[ \t]*(?:\r\n|[\r\n\u2028\u2029]))+[ \t]*").unwrap()
    });
    static CJK: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[\p{Han}\p{Hiragana}\p{Katakana}\u3000-\u303F\uFF01-\uFF60]").unwrap()
    });
    static LIST_ITEM: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"^(?:[-*+•◦▪‣][ \t]|\d{1,3}[.)][ \t]|\d{1,3}、|[一二三四五六七八九十]+、|[(（][\d一二三四五六七八九十]{1,3}[)）])",
        )
        .unwrap()
    });

    let mut joined = String::with_capacity(text.len());
    let mut cursor = 0;
    for boundary in BREAKS.find_iter(text) {
        joined.push_str(&text[cursor..boundary.start()]);
        cursor = boundary.end();
        let line_break = boundary.as_str().trim_matches([' ', '\t']);
        if !matches!(line_break, "\n" | "\r" | "\r\n" | "\u{2028}")
            || joined.is_empty()
            || cursor == text.len()
            || LIST_ITEM.is_match(&text[cursor..])
        {
            joined.push_str(boundary.as_str());
            continue;
        }

        let left = joined.chars().next_back().unwrap();
        let right = text[cursor..].chars().next().unwrap();
        if left == '\u{ad}' {
            joined.pop();
        } else if !CJK.is_match(left.encode_utf8(&mut [0; 4]))
            && !CJK.is_match(right.encode_utf8(&mut [0; 4]))
            && !"-/([{".contains(left)
            && !",.;:!?)]}".contains(right)
        {
            joined.push(' ');
        }
    }
    joined.push_str(&text[cursor..]);
    joined
}

fn merge_clip_texts<'a>(
    clips: impl IntoIterator<Item = (&'a ContentType, &'a [u8])>,
) -> Result<String, String> {
    let mut merged = String::new();
    for (index, (kind, content)) in clips.into_iter().enumerate() {
        let text = String::from_utf8_lossy(content);
        let text = if *kind == ContentType::Files {
            Cow::Owned(join_file_paths(&split_file_paths(&text)))
        } else {
            text
        };
        let separator = if index == 0 { "" } else { "\n" };
        if merged.len() + separator.len() + text.len() > MAX_MERGE_BYTES {
            return Err("Merge exceeds the 50 MB content limit".to_string());
        }
        merged.push_str(separator);
        merged.push_str(&text);
    }
    Ok(merged)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn with_write_clipboard<T>(
    write: impl FnOnce(&mut Clipboard) -> Result<T, String>,
) -> Result<T, String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("Failed to create clipboard: {e}"))?;
    write(&mut clipboard)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn with_write_clipboard<T>(
    write: impl FnOnce(&mut Clipboard) -> Result<T, String>,
) -> Result<T, String> {
    static OWNER: Mutex<Option<Clipboard>> = Mutex::new(None);
    let mut owner = OWNER.lock().unwrap();
    if owner.is_none() {
        *owner = Some(Clipboard::new().map_err(|e| format!("Failed to create clipboard: {e}"))?);
    }
    write(
        owner
            .as_mut()
            .expect("the clipboard owner was created above"),
    )
}

pub fn write_plain_text_to_system_clipboard(
    text: &str,
    marker_state: &Mutex<Option<CopyWrite>>,
) -> Result<(), String> {
    let marker = CopyMarker::from_payload(ContentType::Text, text.as_bytes());
    with_write_clipboard(|clipboard| {
        write_with_marker(marker_state, marker, || {
            clipboard
                .set_text(text)
                .map_err(|e| format!("Failed to write plain text clipboard: {e}"))
        })
    })?;

    log::info!("Copied plain text to clipboard: {} bytes", text.len());
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn clipboard_sequence() -> Option<u64> {
    Some(objc2_app_kit::NSPasteboard::generalPasteboard().changeCount() as u64)
}

#[cfg(target_os = "windows")]
pub(crate) fn clipboard_sequence() -> Option<u64> {
    let sequence = unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
    (sequence != 0).then_some(u64::from(sequence))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) fn clipboard_sequence() -> Option<u64> {
    crate::clipboard::x11_clipboard_sequence()
}

fn should_simulate_paste(mode: PasteMode, auto_paste: bool) -> bool {
    match mode {
        PasteMode::Default => auto_paste,
        PasteMode::Opposite => !auto_paste,
        PasteMode::Copy => false,
    }
}

fn write_clip_to_system_clipboard(
    item: &ClipItem,
    marker_state: &Mutex<Option<CopyWrite>>,
    plain_text_only: bool,
) -> Result<(), String> {
    with_write_clipboard(|clipboard| match &item.content_type {
        ContentType::Text => write_text(clipboard, item, marker_state, plain_text_only),
        ContentType::Image => write_image(clipboard, item, marker_state),
        ContentType::Files => write_files(clipboard, item, marker_state),
    })
}

fn write_text(
    clipboard: &mut Clipboard,
    item: &ClipItem,
    marker_state: &Mutex<Option<CopyWrite>>,
    plain_text_only: bool,
) -> Result<(), String> {
    let text = String::from_utf8_lossy(&item.content).into_owned();
    let marker = CopyMarker::from_payload(ContentType::Text, text.as_bytes());

    let html = item
        .html
        .as_deref()
        .filter(|html| !plain_text_only && !html.is_empty());
    write_with_marker(marker_state, marker, || {
        match html {
            Some(html) => clipboard.set().html(html, Some(text.as_str())),
            None => clipboard.set_text(text.as_str()),
        }
        .map_err(|e| format!("Failed to write text clipboard: {e}"))
    })?;

    log::info!(
        "Copied text clip {} to clipboard: {} chars (html: {})",
        item.id,
        text.len(),
        html.is_some()
    );
    Ok(())
}

fn clip_text(item: &ClipItem) -> Result<&str, String> {
    if item.content_type != ContentType::Text {
        return Err("This action only works on text clips".into());
    }
    std::str::from_utf8(&item.content).map_err(|e| e.to_string())
}

fn write_files(
    clipboard: &mut Clipboard,
    item: &ClipItem,
    marker_state: &Mutex<Option<CopyWrite>>,
) -> Result<(), String> {
    let paths = split_file_paths(&String::from_utf8_lossy(&item.content));
    write_file_paths(clipboard, paths, marker_state)
        .map_err(|e| format!("Failed to copy clip {}: {e}", item.id))
}

fn write_file_paths(
    clipboard: &mut Clipboard,
    paths: Vec<String>,
    marker_state: &Mutex<Option<CopyWrite>>,
) -> Result<(), String> {
    let paths = effective_file_paths(paths)?;
    let marker = CopyMarker::from_payload(ContentType::Files, encode_file_paths(&paths).as_bytes());

    write_with_marker(marker_state, marker, || write_file_list(clipboard, &paths)).map_err(
        |e| {
            format!(
                "Failed to write the file list ({e}). Check that the files exist and ClipLeaf can access them."
            )
        },
    )?;

    log::info!("Copied {} file(s) to clipboard", paths.len());
    Ok(())
}

#[cfg(target_os = "macos")]
fn effective_file_paths(paths: Vec<String>) -> Result<Vec<String>, String> {
    for path in &paths {
        if !std::path::Path::new(path)
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            return Err("File or folder no longer exists".into());
        }
    }
    Ok(paths)
}

#[cfg(not(target_os = "macos"))]
fn effective_file_paths(paths: Vec<String>) -> Result<Vec<String>, String> {
    paths
        .iter()
        .map(|path| {
            std::fs::canonicalize(path)
                .map(|p| p.to_string_lossy().into_owned())
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => "File or folder no longer exists".to_string(),
                    _ => format!("Failed to resolve file path {path}: {e}"),
                })
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn write_file_list(_clipboard: &mut Clipboard, paths: &[String]) -> Result<(), String> {
    objc2::rc::autoreleasepool(|_| {
        write_file_urls(&objc2_app_kit::NSPasteboard::generalPasteboard(), paths)
    })
}

#[cfg(target_os = "macos")]
fn write_file_urls(
    pasteboard: &objc2_app_kit::NSPasteboard,
    paths: &[String],
) -> Result<(), String> {
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::ClassType;
    use objc2_app_kit::{NSPasteboardURLReadingFileURLsOnlyKey, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

    for path in paths {
        let _ = std::fs::File::open(path);
    }

    let mut expected = Vec::new();
    let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
        .iter()
        .map(|path| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            expected.push(
                url.absoluteString()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
            );
            ProtocolObject::from_retained(url)
        })
        .collect();
    if urls.is_empty() {
        return Err("No file paths to write".to_string());
    }

    let objects = NSArray::from_retained_slice(&urls);
    pasteboard.clearContents();
    if !pasteboard.writeObjects(&objects) {
        return Err("NSPasteboard writeObjects returned false".to_string());
    }

    let classes = NSArray::from_slice(&[NSURL::class()]);
    let options = NSDictionary::from_slices(
        &[unsafe { NSPasteboardURLReadingFileURLsOnlyKey }],
        &[NSNumber::numberWithBool(true).as_ref()],
    );
    let urls = unsafe { pasteboard.readObjectsForClasses_options(&classes, Some(&options)) }
        .ok_or("The clipboard did not retain the selected file URLs")?;
    let actual = urls
        .iter()
        .filter_map(|object| object.downcast::<NSURL>().ok()?.absoluteString())
        .map(|url| url.to_string())
        .collect::<Vec<_>>();
    verify_file_list(&expected, &actual)
}

fn verify_file_list(expected: &[String], actual: &[String]) -> Result<(), String> {
    let mut expected = expected.iter().collect::<Vec<_>>();
    let mut actual = actual.iter().collect::<Vec<_>>();
    expected.sort();
    actual.sort();
    if !expected.is_empty() && expected == actual {
        Ok(())
    } else {
        Err("The clipboard did not retain every selected file".into())
    }
}

#[cfg(not(target_os = "macos"))]
fn write_file_list(clipboard: &mut Clipboard, paths: &[String]) -> Result<(), String> {
    let path_bufs: Vec<std::path::PathBuf> = paths.iter().map(std::path::PathBuf::from).collect();
    clipboard
        .set()
        .file_list(&path_bufs)
        .map_err(|e| e.to_string())?;
    let actual = clipboard
        .get()
        .file_list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    verify_file_list(paths, &actual)
}

fn write_image(
    clipboard: &mut Clipboard,
    item: &ClipItem,
    marker_state: &Mutex<Option<CopyWrite>>,
) -> Result<(), String> {
    let img = image::load_from_memory(&item.content)
        .map_err(|e| format!("Failed to decode image clip {}: {e}", item.id))?;
    let (width, height) = img.dimensions();
    let rgba_bytes = img.to_rgba8().into_raw();
    let marker =
        CopyMarker::from_normalized_image_parts(width as usize, height as usize, &rgba_bytes);

    write_with_marker(marker_state, marker, || {
        clipboard
            .set_image(ImageData {
                width: width as usize,
                height: height as usize,
                bytes: Cow::Owned(rgba_bytes),
            })
            .map_err(|e| format!("Failed to write image clipboard: {e}"))
    })?;

    log::info!(
        "Copied image clip {} to clipboard: {}x{}",
        item.id,
        width,
        height
    );
    Ok(())
}

fn write_with_marker(
    marker_state: &Mutex<Option<CopyWrite>>,
    marker: CopyMarker,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    *marker_state.lock().unwrap() = Some(CopyWrite {
        marker: marker.clone(),
        written_at: None,
        sequence: None,
    });
    let result = write();
    *marker_state.lock().unwrap() = result.is_ok().then(|| CopyWrite {
        marker,
        written_at: Some(Instant::now()),
        sequence: clipboard_sequence(),
    });
    result
}

#[cfg(target_os = "macos")]
fn paste_sequence_step(app: &AppHandle, foreground: Option<isize>) -> Result<(), String> {
    use core_graphics::event::{CGEvent, CGEventFlags, KeyCode};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    let pid = foreground.ok_or("No external paste target")? as i32;
    let source = CGEventSource::new(CGEventSourceStateID::Private)
        .map_err(|_| "Could not create paste event source")?;
    let down = CGEvent::new_keyboard_event(source.clone(), KeyCode::ANSI_V, true)
        .map_err(|_| "Could not create paste key press")?;
    let up = CGEvent::new_keyboard_event(source, KeyCode::ANSI_V, false)
        .map_err(|_| "Could not create paste key release")?;
    if crate::window::active_paste_target(app)? != foreground {
        return Err("Paste target changed".into());
    }
    for event in [down, up] {
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        event.post_to_pid(pid);
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn paste_sequence_step(app: &AppHandle, foreground: Option<isize>) -> Result<(), String> {
    let mut keyboard = paste_keyboard()?;
    crate::sequence::forward_paste(app, || {
        if !app.state::<AppState>().sequence.active()
            || crate::window::active_paste_target(app)? != foreground
        {
            return Err("Paste target changed".into());
        }
        if control_held()? {
            keyboard.key(paste_key(), Click).map_err(|e| e.to_string())
        } else {
            press_paste(&mut keyboard, Key::Control)
        }
    })
}

#[cfg(windows)]
fn control_held() -> Result<bool, String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    Ok(unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0)
}

#[cfg(target_os = "linux")]
fn control_held() -> Result<bool, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};
    let (connection, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let root = connection.setup().roots[screen].root;
    let pointer = connection
        .query_pointer(root)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    Ok(pointer.mask.contains(KeyButMask::CONTROL))
}

#[cfg(any(target_os = "macos", windows, test))]
fn wait_for_paste_target(
    mut ready: impl FnMut() -> Result<bool, String>,
    elapsed: impl Fn() -> Duration,
    mut wait: impl FnMut(Duration),
) -> Result<(), String> {
    let limit = Duration::from_millis(500);
    while elapsed() < limit {
        if ready()? {
            return Ok(());
        }
        wait(
            limit
                .saturating_sub(elapsed())
                .min(Duration::from_millis(10)),
        );
    }
    Err("Timed out waiting for paste target".into())
}

#[cfg(any(target_os = "macos", windows))]
async fn simulate_paste(
    app: &AppHandle,
    foreground: Option<isize>,
    #[cfg(target_os = "macos")] target_only: bool,
) -> Result<(), String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        {
            let pid = foreground.ok_or("Missing paste target")? as i32;
            crate::window::run_action_on_main_thread(&app, "foreground restore", move || {
                crate::window::restore_recorded_foreground_window(foreground)
            })
            .map_err(|e| format!("Could not reactivate previous app before paste: {e}"))?;
            let start = Instant::now();
            wait_for_paste_target(
                || Ok(crate::window::frontmost_app_pid() == Some(pid)),
                || start.elapsed(),
                thread::sleep,
            )?;
            thread::sleep(Duration::from_millis(20));
            if target_only {
                return paste_sequence_step(&app, foreground);
            }
            let mut keyboard = paste_keyboard()?;
            if crate::window::active_paste_target(&app)? != foreground {
                return Err("Paste target changed".into());
            }
            press_paste(&mut keyboard, Key::Meta).map_err(|e| {
                format!("accessibility_permission_required_or_input_simulation_failed: {e}")
            })
        }
        #[cfg(windows)]
        {
            use crate::window::{external_foreground, window_process_id};

            let pid = foreground
                .and_then(window_process_id)
                .ok_or("Missing paste target process")?;
            crate::window::restore_recorded_foreground_window(foreground)?;
            let ready = || {
                crate::window::ensure_quickbar_hidden(&app)?;
                Ok(external_foreground().is_some_and(|(_, current_pid)| current_pid == pid))
            };
            let start = Instant::now();
            wait_for_paste_target(ready, || start.elapsed(), thread::sleep)?;
            let mut keyboard = paste_keyboard()?;
            if !ready()? {
                return Err("Paste target changed".into());
            }
            press_paste(&mut keyboard, Key::Control)
        }
    })
    .await
    .map_err(|e| format!("Paste simulation task failed: {e}"))?
}

#[cfg(target_os = "linux")]
async fn simulate_paste(_app: &AppHandle, _foreground: Option<isize>) -> Result<(), String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err("Wayland does not support simulated paste; copied only".into());
    }
    press_paste(&mut paste_keyboard()?, Key::Control)
}

fn paste_keyboard() -> Result<Enigo, String> {
    Enigo::new(&EnigoSettings::default())
        .map_err(|e| format!("Failed to initialize input simulation: {e}"))
}

fn press_paste(enigo: &mut Enigo, modifier: Key) -> Result<(), String> {
    enigo
        .key(modifier, Press)
        .map_err(|e| format!("Failed to press paste modifier: {e}"))?;
    let click_result = enigo
        .key(paste_key(), Click)
        .map_err(|e| format!("Failed to click paste key: {e}"));
    let release_result = enigo
        .key(modifier, Release)
        .map_err(|e| format!("Failed to release paste modifier: {e}"));

    click_result?;
    release_result
}

#[cfg(target_os = "macos")]
fn paste_key() -> Key {
    Key::Other(9)
}

#[cfg(not(target_os = "macos"))]
fn paste_key() -> Key {
    Key::Unicode('v')
}

pub async fn copy_clip_to_clipboard_internal(
    app: &AppHandle,
    clip_id: &str,
    action: ClipAction,
) -> Result<UseOutcome, String> {
    let state = app.state::<AppState>();
    let plain = state.settings.get().takes_plain_text();
    use_clips(
        app,
        state.inner(),
        UseRequest {
            ids: vec![clip_id.to_string()],
            mode: "copy".into(),
            plain,
            action,
            hide: false,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_wait_stops_on_focus_timeout_or_reopened_quickbar() {
        use std::cell::Cell;
        let elapsed = Cell::new(Duration::ZERO);
        let clock = || elapsed.get();
        let sleep = |delay: Duration| elapsed.set(elapsed.get() + delay);
        wait_for_paste_target(|| Ok(clock() >= Duration::from_millis(30)), clock, sleep).unwrap();
        assert_eq!(clock(), Duration::from_millis(30));
        assert!(wait_for_paste_target(|| Err("QuickBar is open".into()), clock, sleep).is_err());
        assert_eq!(clock(), Duration::from_millis(30));
        elapsed.set(Duration::ZERO);
        assert!(wait_for_paste_target(|| Ok(false), clock, sleep).is_err());
        assert_eq!(clock(), Duration::from_millis(500));
    }

    #[test]
    fn copy_marker_is_valid_while_writing_and_expires_after_ttl() {
        let marker = CopyMarker::from_payload(ContentType::Text, b"hello");
        let state = Mutex::new(None);
        write_with_marker(&state, marker.clone(), || {
            let current = state.lock().unwrap();
            let current = current.as_ref().unwrap();
            assert!(current.written_at.is_none());
            assert!(current.matches(&marker, None));
            Ok(())
        })
        .unwrap();

        let mut current = state.lock().unwrap();
        let current = current.as_mut().unwrap();
        assert!(current.written_at.is_some());
        assert!(current.matches(&marker, None));
        assert!(!current.matches(&CopyMarker::from_payload(ContentType::Text, b"other"), None));
        current.sequence = Some(12);
        assert!(!current.matches(&marker, Some(13)));
        current.written_at = Some(Instant::now() - COPY_MARKER_TTL);
        assert!(current.matches(&marker, Some(12)));
        assert!(!current.matches(&marker, None));
    }

    #[test]
    fn failed_write_clears_marker() {
        let marker = CopyMarker::from_payload(ContentType::Text, b"hello");
        let state = Mutex::new(None);
        assert!(write_with_marker(&state, marker, || Err("write failed".into())).is_err());
        assert!(state.lock().unwrap().is_none());
    }

    #[test]
    fn file_verification_rejects_partial_or_different_lists() {
        let expected = vec!["file:///a".into(), "file:///b".into()];
        assert!(verify_file_list(&expected, &expected).is_ok());
        assert!(verify_file_list(&expected, &["file:///b".into(), "file:///a".into()]).is_ok());
        assert!(verify_file_list(&expected, &["file:///a".into()]).is_err());
        assert!(verify_file_list(&expected, &["file:///a".into(), "file:///c".into()]).is_err());
        assert!(verify_file_list(&[], &[]).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn file_urls_round_trip_on_a_background_thread() {
        use objc2::rc::autoreleasepool;
        use objc2_app_kit::NSPasteboard;

        std::thread::spawn(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            let paths = [root.join("Cargo.toml"), root.join("src")]
                .map(|path| path.to_str().unwrap().to_owned());
            let board = NSPasteboard::pasteboardWithUniqueName();
            let result = (0..32).try_for_each(|index| {
                let count = 1 + index % paths.len();
                autoreleasepool(|_| write_file_urls(&board, &paths[..count]))
            });
            let _: () = unsafe { objc2::msg_send![&*board, releaseGlobally] };
            result.unwrap();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn joins_pdf_and_terminal_lines_without_losing_paragraphs() {
        assert_eq!(
            join_wrapped_lines("  first \r\n  paragraph\r\n \r\n第 一\n行，\n继续。\n"),
            "  first paragraph\r\n \r\n第 一行，继续。\n"
        );
        assert_eq!(
            join_wrapped_lines("well-\nknown ex\u{ad}\nample, see\n(details\n)."),
            "well-known example, see (details)."
        );
        assert_eq!(join_wrapped_lines("\n\nplain text\n"), "\n\nplain text\n");
        assert_eq!(
            join_wrapped_lines("one\u{2028}line\u{2029}next"),
            "one line\u{2029}next"
        );
        assert_eq!(
            join_wrapped_lines("git log\n  --oneline"),
            "git log --oneline"
        );
        assert_eq!(
            join_wrapped_lines("Steps:\n- first\nitem\n  * nested\n1. one\n2) two\n3.5 kg"),
            "Steps:\n- first item\n  * nested\n1. one\n2) two 3.5 kg"
        );
        assert_eq!(
            join_wrapped_lines("要点\n一、背景\n（2）方法\n1、结果\n• 结论"),
            "要点\n一、背景\n（2）方法\n1、结果\n• 结论"
        );
    }

    #[test]
    fn merge_budget_counts_separators() {
        let full = vec![b'a'; MAX_MERGE_BYTES - 1];
        assert!(merge_clip_texts([
            (&ContentType::Text, full.as_slice()),
            (&ContentType::Text, b"b".as_slice())
        ])
        .is_err());
    }

    #[test]
    fn failures_after_clipboard_write_report_copy_success() {
        assert_eq!(
            use_outcome(true, Err("focus failed".into())),
            UseOutcome::CopiedOnly
        );
        assert_eq!(
            use_outcome(false, Err("hide failed".into())),
            UseOutcome::Copied
        );
        assert_eq!(use_outcome(true, Ok(())), UseOutcome::PasteRequested);
    }

    #[test]
    fn merge_preserves_selection_order_and_includes_file_paths() {
        let files = encode_file_paths(&["/a/one.txt".into(), "/a/two.txt".into()]);
        let merged = merge_clip_texts([
            (&ContentType::Text, b"first".as_slice()),
            (&ContentType::Files, files.as_bytes()),
            (&ContentType::Text, b"tail".as_slice()),
        ])
        .unwrap();
        assert_eq!(merged, "first\n/a/one.txt\n/a/two.txt\ntail");
    }
}
