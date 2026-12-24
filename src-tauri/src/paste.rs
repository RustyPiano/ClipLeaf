#[cfg(target_os = "macos")]
use std::thread;
use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use arboard::{Clipboard, ImageData};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings as EnigoSettings,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    storage::{
        encode_file_paths, join_file_paths, split_file_paths, ClipItem, ClipStorage, ContentType,
        CopyMarker, PreviousCandidate,
    },
    tray::update_tray_menu,
    AppState,
};

pub(crate) const MAX_MERGE_BYTES: usize = 50_000_000;

const COPY_MARKER_TTL: Duration = Duration::from_secs(2);

pub(crate) struct CopyWrite {
    marker: CopyMarker,
    written_at: Option<Instant>,
    sequence: Option<u64>,
}

impl CopyWrite {
    pub(crate) fn sequence(&self) -> Option<u64> {
        self.sequence
    }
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

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TableLayout {
    Row,
    Column,
}

#[derive(PartialEq, Eq)]
pub enum ClipAction {
    Template(String),
    Single,
    Next(Option<isize>),
    Merge(Option<TableLayout>, Option<String>),
    Files(Option<Vec<usize>>),
    JoinLines,
    CleanLinks,
}

impl TryFrom<&str> for ClipAction {
    type Error = String;

    fn try_from(action: &str) -> Result<Self, Self::Error> {
        match action {
            "copy" => Ok(Self::Single),
            "joinLines" => Ok(Self::JoinLines),
            "cleanLinks" => Ok(Self::CleanLinks),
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

async fn load_items(
    storage: Arc<Mutex<ClipStorage>>,
    ids: Vec<String>,
    merge: bool,
) -> Result<Vec<ClipItem>, String> {
    if ids.is_empty() || ids.len() > 10_000 {
        return Err("Select between 1 and 10000 clips".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let storage = storage.lock().unwrap();
        let tx = storage.read_transaction().map_err(|e| e.to_string())?;
        let mut remaining = MAX_MERGE_BYTES;
        let items = ids
            .iter()
            .map(|id| {
                let item = (if merge {
                    storage.get_for_merge(id, remaining)
                } else {
                    storage.get_by_id(id)
                })
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Clip not found".to_string())?;
                if merge {
                    remaining = remaining
                        .checked_sub(item.content.len())
                        .ok_or("Merge exceeds the 50 MB content limit")?;
                }
                Ok::<_, String>(item)
            })
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(items)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn retain_merge_items(items: &mut Vec<ClipItem>) -> Result<(), String> {
    items.retain(|item| item.content_type != ContentType::Image);
    if items.is_empty() {
        return Err("Merge paste had no text or file clips to merge".into());
    }
    Ok(())
}

fn merge_items(items: &mut Vec<ClipItem>, separator: Option<String>) -> Result<String, String> {
    retain_merge_items(items)?;
    merge_clip_texts(
        items
            .iter()
            .map(|item| (&item.content_type, item.content.as_slice())),
        separator.as_deref().unwrap_or("\n"),
    )
}

pub(crate) fn selected_files(
    output: &crate::photos::FileOutput,
    items: &[ClipItem],
    indices: Option<&[usize]>,
) -> Result<Vec<String>, String> {
    if let Some(indices) = indices {
        if items.len() != 1
            || indices.is_empty()
            || !indices.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err("Invalid file selection".into());
        }
    }
    let mut paths = Vec::new();
    for item in items {
        if item.content_type != ContentType::Files {
            return Err("Only file clips can be pasted as files".into());
        }
        let content = std::str::from_utf8(&item.content).map_err(|error| error.to_string())?;
        let mut group = split_file_paths(content);
        if group.is_empty() {
            return Err("No files available".into());
        }
        if let Some(indices) = indices {
            group = indices
                .iter()
                .map(|&i| group.get(i).cloned().ok_or("Invalid file index"))
                .collect::<Result<_, _>>()?;
        }
        paths.extend(output.paths(&item.id, group)?);
    }
    Ok(paths)
}

fn table_cells(items: &mut Vec<ClipItem>) -> Result<Vec<String>, String> {
    retain_merge_items(items)?;
    items
        .iter()
        .map(|item| merge_text(&item.content_type, &item.content).map(Cow::into_owned))
        .collect()
}

pub async fn preview_table_cells(
    state: &AppState,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut items = load_items(state.query_reader.clone(), ids, true).await?;
    tauri::async_runtime::spawn_blocking(move || table_cells(&mut items))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn preview_clip_text(state: &AppState, id: String) -> Result<String, String> {
    let items = load_items(state.query_reader.clone(), vec![id], true).await?;
    tauri::async_runtime::spawn_blocking(move || Ok(join_wrapped_lines(clip_text(&items[0])?)))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn use_clips(
    app: &AppHandle,
    state: &AppState,
    request: UseRequest,
) -> Result<UseOutcome, String> {
    use_if_current(app, state, request, None)
        .await?
        .ok_or_else(|| "Clipboard changed".into())
}

pub(crate) fn select_previous(
    candidates: &[PreviousCandidate],
) -> Option<(&str, Option<Vec<String>>)> {
    let mut usable = candidates.iter().filter_map(|candidate| {
        let (id, paths) = match candidate {
            PreviousCandidate::Content(id) => return Some((id.as_str(), None)),
            PreviousCandidate::Files(id, paths) => (id, paths.clone()),
            PreviousCandidate::Received { id, root, names } => (
                id,
                crate::storage::received::ready_paths(root, id, names).ok()??,
            ),
        };
        if paths.is_empty() {
            return None;
        }
        Some((id.as_str(), Some(effective_file_paths(paths).ok()?)))
    });
    let _ = usable.next()?;
    #[cfg(target_os = "macos")]
    {
        usable.find(|(_, paths)| {
            paths
                .as_ref()
                .is_none_or(|paths| paths.iter().all(|path| std::fs::File::open(path).is_ok()))
        })
    }
    #[cfg(not(target_os = "macos"))]
    usable.next()
}

pub fn paste_previous(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = use_previous(&app).await {
            if error == crate::photos::OUTPUT_ERROR {
                crate::photos::notify_output_error(&app);
            }
            log::warn!("Could not paste previous item: {error}");
        }
    });
}

async fn use_previous(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.sequence.active() || state.clipboard_use_lock.try_lock().is_err() {
        return Ok(());
    }
    let Some(hide) = crate::window::previous_quickbar_focused(app)? else {
        return Ok(());
    };
    let target = if hide {
        *state.quickbar_foreground_window.lock().unwrap()
    } else {
        crate::window::active_paste_target(app)?
    };
    let storage = state.storage.clone();
    let sequence = clipboard_sequence();
    let selected = tauri::async_runtime::spawn_blocking(move || {
        let candidates = storage.lock().unwrap().previous_candidates()?;
        let selected = select_previous(&candidates).map(|(id, paths)| (id.to_owned(), paths));
        Ok::<_, rusqlite::Error>(selected.map(|(id, paths)| (candidates, id, paths)))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    let Some((candidates, id, paths)) = selected else {
        return Ok(());
    };
    let Ok(_operation) = state.clipboard_use_lock.try_lock() else {
        return Ok(());
    };
    if state.sequence.active() || crate::window::previous_quickbar_focused(app)? != Some(hide) {
        return Ok(());
    }
    if !hide {
        check_target(app, PasteSource::Previous, target)?;
    }
    let storage = state.storage.clone();
    let marker = state.last_copied_by_us.clone();
    let plain = state.settings.get().takes_plain_text();
    let output = state.file_output.lock().unwrap().clone();
    let written = tauri::async_runtime::spawn_blocking(move || {
        let current = || {
            storage
                .lock()
                .unwrap()
                .previous_is_current(&candidates)
                .map_err(|e| e.to_string())
        };
        if let Some(paths) = paths {
            let paths = output.paths(&id, paths)?;
            if !current()?
                || !with_write_clipboard(|cb| {
                    write_resolved_file_paths(cb, &paths, &marker, sequence)
                })?
            {
                return Ok::<_, String>(None);
            }
        } else {
            let item = storage
                .lock()
                .unwrap()
                .get_by_id(&id)
                .map_err(|e| e.to_string())?;
            let Some(item) = item else { return Ok(None) };
            let prepared = PreparedClip::new(&item)?;
            if !current()? || clipboard_sequence() != sequence {
                return Ok(None);
            }
            prepared.write(&marker, plain, || Ok(()))?;
        }
        Ok(Some(id))
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(id) = written {
        finish_use(
            app,
            &state,
            true,
            hide,
            target,
            PasteSource::Previous,
            vec![id],
        )
        .await;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PasteSource {
    Regular,
    Sequence,
    Previous,
}

async fn use_if_current(
    app: &AppHandle,
    state: &AppState,
    request: UseRequest,
    expected: Option<u64>,
) -> Result<Option<UseOutcome>, String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    let UseRequest {
        ids,
        mode,
        plain,
        action,
        hide,
    } = request;
    let mode = PasteMode::try_from(mode.as_str())?;
    let (source, simulate, foreground) = match action {
        ClipAction::Next(target) => (PasteSource::Sequence, true, target),
        _ => (
            PasteSource::Regular,
            should_simulate_paste(mode, state.settings.get().auto_paste),
            *state.quickbar_foreground_window.lock().unwrap(),
        ),
    };
    if simulate && !hide {
        check_target(app, source, foreground)?;
    }
    let merge = matches!(action, ClipAction::Merge(..) | ClipAction::Files(_));
    let mut items = load_items(state.storage.clone(), ids, merge).await?;

    let marker = state.last_copied_by_us.clone();
    let rules = state.link_rules.lock().unwrap().clone();
    let output = state.file_output.lock().unwrap().clone();
    let Some(ids) = tauri::async_runtime::spawn_blocking(move || {
        if !merge && items.len() != 1 {
            return Err("A single copy requires exactly one clip".into());
        }
        let item = &items[0];
        match action {
            ClipAction::Merge(layout, separator) => {
                if let Some(layout) = layout {
                    let (text, html) = table_formats(&table_cells(&mut items)?, layout)?;
                    write_table(&text, &html, false, &marker)?;
                } else {
                    let merged = merge_items(&mut items, separator)?;
                    write_plain_text_to_system_clipboard(&merged, &marker)?;
                }
            }
            ClipAction::Template(text) => {
                if !item.is_pinned
                    || item.content_type != ContentType::Text
                    || item.content.len() > crate::storage::MAX_TEXT_DETAIL_BYTES
                {
                    return Err("Expected a complete text favorite".into());
                }
                write_plain_text_to_system_clipboard(&text, &marker)?;
            }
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
            ClipAction::Single | ClipAction::Next(_) if item.content_type != ContentType::Files => {
                PreparedClip::new(item)?.write(&marker, plain, || Ok(()))?;
            }
            ClipAction::Files(_) | ClipAction::Single | ClipAction::Next(_) => {
                let indices = match &action {
                    ClipAction::Files(indices) => indices.as_deref(),
                    _ => None,
                };
                let paths = selected_files(&output, &items, indices)?;
                if !with_write_clipboard(|cb| write_file_paths(cb, paths, &marker, expected))? {
                    return Ok(None);
                }
            }
        }
        Ok::<_, String>(Some(
            items.into_iter().map(|item| item.id).collect::<Vec<_>>(),
        ))
    })
    .await
    .map_err(|error| error.to_string())??
    else {
        return Ok(None);
    };

    Ok(Some(
        finish_use(app, state, simulate, hide, foreground, source, ids).await,
    ))
}

async fn finish_use(
    app: &AppHandle,
    state: &AppState,
    simulate: bool,
    hide: bool,
    foreground: Option<isize>,
    source: PasteSource,
    ids: Vec<String>,
) -> UseOutcome {
    let outcome = finish_copy(app, state, simulate, hide, foreground, source).await;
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
            if source != PasteSource::Sequence {
                let _ = app.emit("clips-used", ());
            }
        }
        result => log::warn!("Copied content, but failed to update recent history: {result:?}"),
    }
    update_tray_menu(app);
    outcome
}

pub(crate) async fn use_fragment(
    app: &AppHandle,
    state: &AppState,
    target: Option<isize>,
    write: impl FnOnce(&Mutex<Option<CopyWrite>>) -> Result<(), String> + Send + 'static,
) -> Result<UseOutcome, String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    check_target(app, PasteSource::Sequence, target)?;
    let marker = state.last_copied_by_us.clone();
    tauri::async_runtime::spawn_blocking(move || write(&marker))
        .await
        .map_err(|e| e.to_string())??;
    Ok(finish_copy(app, state, true, false, target, PasteSource::Sequence).await)
}

pub async fn use_draft(
    app: &AppHandle,
    state: &AppState,
    text: Option<String>,
    mode: &str,
    cells: Option<Vec<Vec<String>>>,
    plain: bool,
) -> Result<UseOutcome, String> {
    use_output(app, state, mode, move |marker| match (text, cells) {
        (Some(text), None) if !text.trim().is_empty() => {
            write_plain_text_to_system_clipboard(&text, marker)
        }
        (None, Some(rows)) if !rows.is_empty() && rows.iter().all(|row| !row.is_empty()) => {
            let (text, html) = table_rows(rows.iter().map(Vec::as_slice))?;
            write_table(&text, &html, plain, marker)
        }
        _ => Err("Expected text or selected cells".into()),
    })
    .await
}

pub(crate) async fn use_output(
    app: &AppHandle,
    state: &AppState,
    mode: &str,
    write: impl FnOnce(&Mutex<Option<CopyWrite>>) -> Result<(), String> + Send + 'static,
) -> Result<UseOutcome, String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    let foreground = *state.quickbar_foreground_window.lock().unwrap();
    let mode = PasteMode::try_from(mode)?;
    let simulate = should_simulate_paste(mode, state.settings.get().auto_paste);
    let marker = state.last_copied_by_us.clone();
    tauri::async_runtime::spawn_blocking(move || write(&marker))
        .await
        .map_err(|e| e.to_string())??;
    Ok(finish_copy(
        app,
        state,
        simulate,
        mode != PasteMode::Copy,
        foreground,
        PasteSource::Regular,
    )
    .await)
}

async fn finish_copy(
    app: &AppHandle,
    state: &AppState,
    simulate: bool,
    hide: bool,
    foreground: Option<isize>,
    source: PasteSource,
) -> UseOutcome {
    let mut released = None;
    let action = async {
        let ready = if source == PasteSource::Previous {
            let result = wait_for_modifiers().await;
            if state.sequence.active()
                || crate::window::previous_quickbar_focused(app)? != Some(hide)
            {
                return Err("Paste target changed".into());
            }
            result
        } else if cfg!(windows) && simulate && source == PasteSource::Regular {
            wait_for_modifiers().await
        } else {
            Ok(())
        };
        if hide && (!simulate || ready.is_err()) {
            crate::window::finish_quickbar_use(app, true)?;
            return ready;
        }
        ready?;
        if source == PasteSource::Previous {
            released = crate::shortcuts::release_paste_key(app, &state.settings.get())?;
        }
        if hide {
            crate::window::finish_quickbar_use(app, false)?;
        }
        if simulate {
            if !hide {
                check_target(app, source, foreground)?;
                return paste_to_foreground(app, foreground, source);
            }
            let result = simulate_paste(app, foreground).await;
            if !cfg!(target_os = "macos") && result.is_err() && crate::accessibility::is_trusted() {
                if let Err(restore_error) = crate::window::finish_quickbar_use(app, true) {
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
    if let Some(binding) = released {
        if let Err(error) = crate::shortcuts::restore_paste_key(app, binding) {
            log::error!("Failed to restore paste shortcut: {error}");
            let _ = app.emit("shortcut-failed", ());
        }
    }
    let outcome = use_outcome(simulate, action);
    if outcome == UseOutcome::CopiedOnly
        && (source == PasteSource::Previous || crate::accessibility::is_trusted())
    {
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

fn merge_text<'a>(kind: &ContentType, content: &'a [u8]) -> Result<Cow<'a, str>, String> {
    let text = std::str::from_utf8(content).map_err(|e| e.to_string())?;
    Ok(if *kind == ContentType::Files {
        Cow::Owned(join_file_paths(&split_file_paths(text)))
    } else {
        Cow::Borrowed(text)
    })
}

fn write_table(
    text: &str,
    html: &str,
    plain: bool,
    marker: &Mutex<Option<CopyWrite>>,
) -> Result<(), String> {
    let copy_marker = CopyMarker::from_payload(ContentType::Text, text.as_bytes());
    PreparedClip::Text(text, Some(html), copy_marker).write(marker, plain, || Ok(()))
}

fn table_formats(cells: &[String], layout: TableLayout) -> Result<(String, String), String> {
    let width = if layout == TableLayout::Column {
        1
    } else {
        cells.len().max(1)
    };
    table_rows(cells.chunks(width))
}

fn table_rows<'a>(
    rows: impl IntoIterator<Item = &'a [String]>,
) -> Result<(String, String), String> {
    let mut text = String::new();
    let mut html = String::from(r#"<table style="white-space:pre-wrap"><tr>"#);
    for (row_index, row) in rows.into_iter().enumerate() {
        if row_index > 0 {
            text.push('\n');
            html.push_str("</tr><tr>");
        }
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                text.push('\t');
            }
            if cell.contains(['\t', '\n', '\r', '"']) {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
            let as_text = (cell.len() >= 12 || (cell.len() > 1 && cell.starts_with('0')))
                && cell.bytes().all(|b| b.is_ascii_digit());
            html.push_str(if as_text {
                r#"<td style="mso-number-format:'\@'">"#
            } else {
                "<td>"
            });
            let mut chars = cell.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '&' => html.push_str("&amp;"),
                    '<' => html.push_str("&lt;"),
                    '>' => html.push_str("&gt;"),
                    '"' => html.push_str("&quot;"),
                    '\'' => html.push_str("&#39;"),
                    '\r' | '\n' => {
                        if c == '\r' && chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        html.push_str(r#"<br style="mso-data-placement:same-cell">"#);
                    }
                    _ => html.push(c),
                }
                if html.len() > MAX_MERGE_BYTES {
                    return Err("Merge exceeds the 50 MB content limit".into());
                }
            }
            html.push_str("</td>");
        }
    }
    html.push_str("</tr></table>");
    if text.len() > MAX_MERGE_BYTES || html.len() > MAX_MERGE_BYTES {
        return Err("Merge exceeds the 50 MB content limit".into());
    }
    Ok((text, html))
}

fn merge_clip_texts<'a>(
    clips: impl IntoIterator<Item = (&'a ContentType, &'a [u8])>,
    separator: &str,
) -> Result<String, String> {
    let mut merged = String::new();
    for (index, (kind, content)) in clips.into_iter().enumerate() {
        let text = merge_text(kind, content)?;
        let separator = if index == 0 { "" } else { separator };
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

pub(crate) enum PreparedClip<'a> {
    Text(&'a str, Option<&'a str>, CopyMarker),
    Image(ImageData<'static>, CopyMarker),
}

impl<'a> PreparedClip<'a> {
    pub(crate) fn new(item: &'a ClipItem) -> Result<Self, String> {
        match item.content_type {
            ContentType::Text => Ok(Self::Text(
                clip_text(item)?,
                item.html.as_deref().filter(|s| !s.is_empty()),
                CopyMarker::from_payload(ContentType::Text, &item.content),
            )),
            ContentType::Image => {
                let image = image::load_from_memory(&crate::output::png(item)?)
                    .map_err(|e| format!("Failed to decode image clip {}: {e}", item.id))?;
                Ok(Self::image(image.into_rgba8()))
            }
            ContentType::Files => Err("Expected text or image".into()),
        }
    }

    pub(crate) fn image(image: image::RgbaImage) -> Self {
        let data = ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Owned(image.into_raw()),
        };
        let marker = CopyMarker::from_normalized_image_parts(data.width, data.height, &data.bytes);
        Self::Image(data, marker)
    }

    pub(crate) fn write(
        self,
        state: &Mutex<Option<CopyWrite>>,
        plain: bool,
        check: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        with_write_clipboard(|clipboard| {
            check()?;
            match self {
                Self::Text(text, html, marker) => write_with_marker(state, marker, || {
                    match html.filter(|_| !plain) {
                        Some(html) => clipboard.set().html(html, Some(text)),
                        None => clipboard.set_text(text),
                    }
                    .map_err(|e| format!("Failed to write text clipboard: {e}"))
                }),
                Self::Image(data, marker) => write_with_marker(state, marker, || {
                    clipboard
                        .set_image(data)
                        .map_err(|e| format!("Failed to write image clipboard: {e}"))
                }),
            }
        })
    }
}

fn clip_text(item: &ClipItem) -> Result<&str, String> {
    if item.content_type != ContentType::Text {
        return Err("This action only works on text clips".into());
    }
    std::str::from_utf8(&item.content).map_err(|e| e.to_string())
}

fn download_still_current(expected: Option<u64>, current: Option<u64>) -> bool {
    expected.is_some() && expected == current
}

pub(crate) fn write_file(path: String, marker: &Mutex<Option<CopyWrite>>) -> Result<(), String> {
    with_write_clipboard(|cb| write_file_paths(cb, vec![path], marker, None)).map(|_| ())
}

fn write_file_paths(
    clipboard: &mut Clipboard,
    paths: Vec<String>,
    marker_state: &Mutex<Option<CopyWrite>>,
    expected: Option<u64>,
) -> Result<bool, String> {
    let paths = effective_file_paths(paths)?;
    #[cfg(target_os = "macos")]
    for path in &paths {
        let _ = std::fs::File::open(path);
    }
    write_resolved_file_paths(clipboard, &paths, marker_state, expected)
}

fn write_resolved_file_paths(
    clipboard: &mut Clipboard,
    paths: &[String],
    marker_state: &Mutex<Option<CopyWrite>>,
    expected: Option<u64>,
) -> Result<bool, String> {
    let marker = CopyMarker::from_payload(ContentType::Files, encode_file_paths(paths).as_bytes());

    if expected.is_some() && !download_still_current(expected, clipboard_sequence()) {
        return Ok(false);
    }
    write_with_marker(marker_state, marker, || write_file_list(clipboard, paths)).map_err(
        |e| {
            format!(
                "Failed to write the file list ({e}). Check that the files exist and ClipLeaf can access them."
            )
        },
    )?;

    log::info!("Copied {} file(s) to clipboard", paths.len());
    Ok(true)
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

fn check_target(
    app: &AppHandle,
    source: PasteSource,
    foreground: Option<isize>,
) -> Result<(), String> {
    if app.state::<AppState>().sequence.active() != (source == PasteSource::Sequence)
        || crate::window::active_paste_target(app)? != foreground
    {
        return Err("Paste target changed".into());
    }
    Ok(())
}

async fn wait_for_modifiers() -> Result<(), String> {
    if !crate::accessibility::is_trusted() {
        return Err("Accessibility permission missing".into());
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err("Wayland does not support simulated paste; copied only".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        let deadline = Instant::now() + Duration::from_secs(1);
        #[cfg(target_os = "linux")]
        let display = x11rb::connect(None).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let modifiers_held = || {
            use x11rb::protocol::xproto::KeyButMask as Mask;
            key_mask(&display).map(|mask| {
                mask.intersects(Mask::CONTROL | Mask::SHIFT | Mask::MOD1 | Mask::MOD4 | Mask::MOD5)
            })
        };
        while Instant::now() < deadline {
            if !modifiers_held()? {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("Paste modifiers still held".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
pub(crate) fn modifier_flags() -> Result<core_graphics::event::CGEventFlags, String> {
    use core_graphics::event::CGEvent;
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .map_err(|_| "Could not query keyboard state")?;
    let event = CGEvent::new(source).map_err(|_| "Could not query modifier keys")?;
    Ok(event.get_flags())
}

#[cfg(target_os = "macos")]
fn modifiers_held() -> Result<bool, String> {
    use core_graphics::event::CGEventFlags as Flags;
    Ok(modifier_flags()?.intersects(
        Flags::CGEventFlagShift
            | Flags::CGEventFlagCommand
            | Flags::CGEventFlagAlternate
            | Flags::CGEventFlagControl
            | Flags::CGEventFlagSecondaryFn,
    ))
}

#[cfg(target_os = "macos")]
fn paste_to_foreground(
    app: &AppHandle,
    foreground: Option<isize>,
    paste_source: PasteSource,
) -> Result<(), String> {
    use core_graphics::event::{CGEvent, CGEventFlags, KeyCode};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    let pid = foreground.ok_or("No external paste target")? as i32;
    if !crate::accessibility::is_trusted() {
        return Err("Accessibility permission missing".into());
    }
    let source = CGEventSource::new(CGEventSourceStateID::Private)
        .map_err(|_| "Could not create paste event source")?;
    let down = CGEvent::new_keyboard_event(source.clone(), KeyCode::ANSI_V, true)
        .map_err(|_| "Could not create paste key press")?;
    let up = CGEvent::new_keyboard_event(source, KeyCode::ANSI_V, false)
        .map_err(|_| "Could not create paste key release")?;
    check_target(app, paste_source, foreground)?;
    for event in [down, up] {
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        event.post_to_pid(pid);
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn paste_to_foreground(
    app: &AppHandle,
    foreground: Option<isize>,
    source: PasteSource,
) -> Result<(), String> {
    let mut keyboard = Enigo::new(&EnigoSettings::default())
        .map_err(|e| format!("Failed to initialize input simulation: {e}"))?;
    if source != PasteSource::Sequence {
        check_target(app, source, foreground)?;
        return press_paste(&mut keyboard, Key::Control);
    }
    crate::sequence::forward_paste(app, || {
        check_target(app, source, foreground)?;
        if control_held()? {
            keyboard.key(paste_key(), Click).map_err(|e| e.to_string())
        } else {
            press_paste(&mut keyboard, Key::Control)
        }
    })
}

#[cfg(windows)]
pub(crate) fn key_held(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    (unsafe { GetAsyncKeyState(i32::from(key.0)) }) < 0
}

#[cfg(windows)]
fn control_held() -> Result<bool, String> {
    Ok(key_held(
        windows::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL,
    ))
}

#[cfg(windows)]
fn modifiers_held() -> Result<bool, String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    Ok([VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(key_held))
}

#[cfg(target_os = "linux")]
fn control_held() -> Result<bool, String> {
    let display = x11rb::connect(None).map_err(|e| e.to_string())?;
    Ok(key_mask(&display)?.contains(x11rb::protocol::xproto::KeyButMask::CONTROL))
}

#[cfg(target_os = "linux")]
pub(crate) fn key_mask(
    (connection, screen): &(x11rb::rust_connection::RustConnection, usize),
) -> Result<x11rb::protocol::xproto::KeyButMask, String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;
    let root = connection.setup().roots[*screen].root;
    let pointer = connection
        .query_pointer(root)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    Ok(pointer.mask)
}

#[cfg(target_os = "macos")]
async fn simulate_paste(app: &AppHandle, foreground: Option<isize>) -> Result<(), String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || simulate_paste_blocking(&app, foreground))
        .await
        .map_err(|e| format!("Paste simulation task failed: {e}"))?
}

#[cfg(any(target_os = "macos", test))]
fn macos_target_ready(pid: i32, frontmost: Option<i32>, panel_key: bool, pinned: bool) -> bool {
    frontmost == Some(pid) && (pinned || !panel_key)
}

#[cfg(target_os = "macos")]
fn simulate_paste_blocking(app: &AppHandle, foreground: Option<isize>) -> Result<(), String> {
    if !crate::accessibility::is_trusted() {
        if let Err(e) = app.emit("accessibility-permission-required", ()) {
            log::error!("Failed to emit accessibility-permission-required event: {e}");
        }
        crate::accessibility::guide_reauthorization(app);
        return Err("Accessibility permission missing; cannot auto-paste".into());
    }

    let pid = foreground.ok_or("Missing paste target")? as i32;
    let window = crate::window::get_window(app, crate::window::QUICKBAR_WINDOW_LABEL)?;
    let pinned = crate::window::window_pinned();
    crate::window::check_recorded_target(app, foreground)?;
    if crate::window::frontmost_app_pid() != Some(pid) {
        let handle = app.clone();
        crate::window::run_action_on_main_thread(app, "foreground restore", move || {
            crate::window::check_recorded_target(&handle, foreground)?;
            crate::window::restore_recorded_foreground_window(foreground)
        })?;
    }
    let ready = || -> Result<bool, String> {
        if pinned != crate::window::window_pinned()
            || window.is_visible().map_err(|e| e.to_string())? != pinned
        {
            return Err("QuickBar changed before paste".into());
        }
        Ok(macos_target_ready(
            pid,
            crate::window::frontmost_app_pid(),
            window.is_focused().map_err(|e| e.to_string())?,
            pinned,
        ))
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let target_ready = ready()?;
        if Instant::now() >= deadline {
            return Err(format!("Timed out waiting for keyboard focus in app {pid}"));
        }
        if target_ready {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(Duration::from_millis(20));

    if pinned {
        if !crate::window::window_pinned() {
            return Err("QuickBar unpinned before paste".into());
        }
        return paste_to_foreground(app, foreground, PasteSource::Regular);
    }
    let mut enigo = Enigo::new(&EnigoSettings::default())
        .map_err(|e| format!("Failed to initialize input simulation: {e}"))?;
    if !ready()? {
        return Err("Paste target changed".into());
    }
    check_target(app, PasteSource::Regular, foreground)?;
    press_paste(&mut enigo, Key::Meta)
        .map_err(|e| format!("accessibility_permission_required_or_input_simulation_failed: {e}"))
}

#[cfg(target_os = "windows")]
async fn wait_for_paste_target(matches: impl Fn(Option<isize>) -> bool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        if matches(crate::window::external_foreground()) {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::sleep(remaining.min(Duration::from_millis(10))).await;
    }
    Err("Timed out waiting for paste target".into())
}

#[cfg(target_os = "windows")]
async fn simulate_paste(app: &AppHandle, foreground: Option<isize>) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;

    crate::window::check_recorded_target(app, foreground)?;
    if crate::window::target_kept_focus(foreground) {
        wait_for_paste_target(|current| current == foreground).await?;
        return send_paste_shortcut(Key::Control);
    }
    crate::window::restore_recorded_foreground_window(foreground)?;
    if crate::window::window_pinned() {
        wait_for_paste_target(|current| current == foreground).await?;
        return paste_to_foreground(app, foreground, PasteSource::Regular);
    }
    let process_id =
        |window: isize| crate::window::target::window_process_id(HWND(window as *mut _));
    let pid = foreground
        .map(process_id)
        .filter(|pid| *pid != 0)
        .ok_or("Missing paste target process")?;
    let target_active = |current: Option<isize>| current.map(process_id) == Some(pid);
    wait_for_paste_target(target_active).await?;
    if app
        .get_webview_window(crate::window::QUICKBAR_WINDOW_LABEL)
        .is_none_or(|window| window.is_visible().unwrap_or(true))
    {
        return Err("QuickBar reopened before the paste was sent".into());
    }
    if !target_active(crate::window::external_foreground()) {
        return Err("Paste target changed".into());
    }
    send_paste_shortcut(Key::Control)
}

#[cfg(target_os = "linux")]
async fn simulate_paste(_app: &AppHandle, _foreground: Option<isize>) -> Result<(), String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err("Wayland does not support simulated paste; copied only".into());
    }
    send_paste_shortcut(Key::Control)
}

#[cfg(not(target_os = "macos"))]
fn send_paste_shortcut(modifier: Key) -> Result<(), String> {
    let mut enigo = Enigo::new(&EnigoSettings::default())
        .map_err(|e| format!("Failed to initialize input simulation: {e}"))?;
    press_paste(&mut enigo, modifier)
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

pub async fn copy_download(
    app: &AppHandle,
    id: String,
    sequence: Option<u64>,
) -> Result<bool, String> {
    if !download_still_current(sequence, clipboard_sequence()) {
        return Ok(false);
    }
    let state = app.state::<AppState>();
    let request = UseRequest {
        ids: vec![id],
        mode: "copy".into(),
        plain: false,
        action: ClipAction::Single,
        hide: false,
    };
    Ok(use_if_current(app, &state, request, sequence)
        .await?
        .is_some())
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
    fn macos_paste_requires_the_target_in_front_and_waits_for_an_unpinned_panel() {
        assert!(macos_target_ready(42, Some(42), false, false));
        assert!(!macos_target_ready(42, Some(42), true, false));
        assert!(macos_target_ready(42, Some(42), true, true));
        for pinned in [true, false] {
            assert!(!macos_target_ready(42, Some(7), false, pinned));
            assert!(!macos_target_ready(42, None, false, pinned));
        }
    }

    #[test]
    fn downloaded_files_require_the_original_sequence() {
        assert!(download_still_current(Some(42), Some(42)));
        assert!(!download_still_current(Some(42), Some(43)));
        assert!(!download_still_current(Some(42), None));
        assert!(!download_still_current(None, None));
    }

    #[test]
    fn image_is_decoded_and_marked_before_writing() {
        let rgba = image::RgbaImage::new(3, 2);
        let mut png = std::io::Cursor::new(vec![]);
        rgba.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut item =
            crate::storage::test_support::test_item("img", png.get_ref(), 1, false, None);
        item.content_type = ContentType::Image;
        let PreparedClip::Image(data, marker) = PreparedClip::new(&item).unwrap() else {
            panic!()
        };
        assert_eq!((data.width, data.height), (3, 2));
        assert_eq!(
            marker,
            CopyMarker::from_normalized_image_parts(3, 2, rgba.as_raw())
        );
        item.content.clear();
        assert!(PreparedClip::new(&item).is_err());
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
    fn file_selections_resolve_paths_from_records() {
        use crate::storage::test_support::test_item;
        let output = crate::photos::FileOutput::new(std::env::temp_dir());
        let mut items = Vec::new();
        for (id, paths) in [("a", ["one\nfile", "two"]), ("b", ["three", "four"])] {
            let paths = encode_file_paths(&paths.map(String::from));
            let mut item = test_item(id, paths.as_bytes(), 1, false, None);
            item.content_type = ContentType::Files;
            items.push(item);
        }
        assert_eq!(
            selected_files(&output, &items, None).unwrap(),
            ["one\nfile", "two", "three", "four"]
        );
        assert_eq!(
            selected_files(&output, &items[..1], Some(&[1])).unwrap(),
            ["two"]
        );
        assert!(selected_files(&output, &items[..1], Some(&[2])).is_err());
        assert!(selected_files(&output, &items[..1], Some(&[])).is_err());
        assert!(selected_files(&output, &items, Some(&[0])).is_err());
    }

    #[test]
    fn selected_table_cells_keep_row_boundaries() {
        let rows: [&[String]; 2] = [&["01".into(), "x".into()], &["".into(), "a\nb".into()]];
        let (text, html) = table_rows(rows).unwrap();
        assert_eq!(text, "01\tx\n\t\"a\nb\"");
        assert!(html.contains("<td>x</td></tr><tr><td></td>"));
    }

    #[test]
    fn table_keeps_paths_in_one_cell_and_skips_image_timestamps() {
        use crate::storage::test_support::test_item;
        let paths = encode_file_paths(&["/a/one".into(), "/a/two".into()]);
        let mut files = test_item("files", paths.as_bytes(), 1, false, None);
        files.content_type = ContentType::Files;
        let mut image = test_item("image", &[], 2, false, None);
        image.content_type = ContentType::Image;
        let mut items = vec![files, image, test_item("text", b"tail", 3, false, None)];
        let cells = table_cells(&mut items).unwrap();
        assert_eq!(cells, ["/a/one\n/a/two", "tail"]);
        assert_eq!(
            items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["files", "text"]
        );
        assert_eq!(
            table_formats(&cells, TableLayout::Row).unwrap().0,
            "\"/a/one\n/a/two\"\ttail"
        );
    }

    #[test]
    fn table_escapes_cells_and_keeps_multiline_text_in_one_cell() {
        let cells = ["A\tB".into(), "x\r\ny".into(), "<&>\"'".into()];
        let (text, html) = table_formats(&cells, TableLayout::Row).unwrap();
        assert_eq!(text, "\"A\tB\"\t\"x\r\ny\"\t\"<&>\"\"'\"");
        assert_eq!(html.matches("<tr>").count(), 1);
        assert!(html.contains(r#"x<br style="mso-data-placement:same-cell">y"#));
        assert!(html.contains("&lt;&amp;&gt;&quot;&#39;"));
        let (text, html) = table_formats(&cells, TableLayout::Column).unwrap();
        assert_eq!(text, "\"A\tB\"\n\"x\r\ny\"\n\"<&>\"\"'\"");
        assert_eq!(html.matches("<tr>").count(), 3);
    }

    #[test]
    fn table_protects_only_leading_zeros_and_long_numeric_ids() {
        let cells = ["01", "123456789012", "0", "12345678901", "00x", "0.5"].map(String::from);
        let (text, html) = table_formats(&cells, TableLayout::Row).unwrap();
        assert_eq!(text, cells.join("\t"));
        assert_eq!(html.matches(r#"mso-number-format:'\@'"#).count(), 2);
        assert!(html.contains("<td>0</td><td>12345678901</td><td>00x</td><td>0.5</td>"));
    }

    #[test]
    fn merge_uses_the_selected_separator_between_records() {
        let clips = [
            (&ContentType::Text, b"a\nb".as_slice()),
            (&ContentType::Text, b"c".as_slice()),
        ];
        assert_eq!(merge_clip_texts(clips, "").unwrap(), "a\nbc");
        assert_eq!(merge_clip_texts(clips, "，").unwrap(), "a\nb，c");
    }

    #[test]
    fn merge_budget_counts_separators() {
        let full = vec![b'a'; MAX_MERGE_BYTES - 1];
        assert!(merge_clip_texts(
            [
                (&ContentType::Text, full.as_slice()),
                (&ContentType::Text, b"b".as_slice())
            ],
            "\n"
        )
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
        let merged = merge_clip_texts(
            [
                (&ContentType::Text, b"first".as_slice()),
                (&ContentType::Files, files.as_bytes()),
                (&ContentType::Text, b"tail".as_slice()),
            ],
            "\n",
        )
        .unwrap();
        assert_eq!(merged, "first\n/a/one.txt\n/a/two.txt\ntail");
    }
}
