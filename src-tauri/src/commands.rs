use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, State};

use crate::accessibility::AccessibilityInfo;
use crate::links::LinkRules;
use crate::settings::Settings;
use crate::storage::annotations::{Annotation, AnnotationSource, AnnotationUpdate};
use crate::storage::image_queue::QrPriority;
use crate::storage::{
    current_timestamp, ClipFilter, ClipStorage, ContentType, FavoritesFile, FrontendClipDetail,
    FrontendClipItem, ImageCleanup, StorageUsage,
};
use crate::tray::update_tray_menu;
use crate::AppState;

const MAX_BATCH_IDS: usize = 10_000;

pub(crate) async fn with_storage<T, F>(storage: Arc<Mutex<ClipStorage>>, op: F) -> Result<T, String>
where
    F: FnOnce(&mut ClipStorage) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || op(&mut storage.lock().unwrap()))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) async fn with_reader<T: Send + 'static>(
    state: &AppState,
    query: impl FnOnce(&ClipStorage) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    with_storage(state.query_reader.clone(), move |reader| {
        let tx = reader.read_transaction().map_err(|e| e.to_string())?;
        let result = query(reader)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn get_recent_clips(
    state: State<'_, AppState>,
    limit: usize,
    before_timestamp: Option<f64>,
    before_id: Option<String>,
    filter: Option<String>,
    source_app: Option<String>,
) -> Result<crate::storage::RecentClipsPage, String> {
    if limit == 0 {
        return Err("Invalid history page size".into());
    }
    let filter = ClipFilter::from_optional(filter.as_deref())?;
    with_reader(&state, move |storage| {
        let before = before_timestamp.zip(before_id.as_deref());
        storage
            .get_recent_clip_previews_page(limit, before, filter, source_app.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_copy_history(
    state: State<'_, AppState>,
    id: String,
    limit: usize,
    cursor: Option<crate::storage::CopyHistoryCursor>,
) -> Result<crate::storage::CopyHistoryPage, String> {
    if limit == 0 || limit > MAX_BATCH_IDS {
        return Err("Invalid history page size".into());
    }
    with_reader(&state, move |storage| {
        storage
            .get_copy_history(&id, limit, cursor)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_pinned_clips(state: State<'_, AppState>) -> Result<Vec<FrontendClipItem>, String> {
    with_reader(&state, |storage| {
        let items = storage
            .get_pinned_clip_previews(-1)
            .map_err(|e| e.to_string())?;
        Ok(items
            .into_iter()
            .map(FrontendClipItem::from_preview)
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn get_annotation(
    state: State<'_, AppState>,
    id: String,
) -> Result<AnnotationSource, String> {
    with_reader(&state, move |storage| storage.annotation_source(&id)).await
}

async fn update_annotation(
    app: AppHandle,
    state: &AppState,
    id: String,
    annotation: Option<Annotation>,
) -> Result<AnnotationUpdate, String> {
    let _operation = state.clipboard_use_lock.lock().await;
    let storage = state.storage.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let update = storage
            .lock()
            .unwrap()
            .update_annotation(&id, annotation.as_ref())
            .map_err(|e| e.to_string())?;
        crate::output::invalidate_preview(&id);
        if let Err(error) = crate::tray::refresh_menu(&app, true, Some(&id)) {
            log::error!("Failed to refresh tray menu after annotation change: {error}");
        }
        Ok(update)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_annotation(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<AnnotationUpdate, String> {
    let id = request
        .headers()
        .get("clip-id")
        .ok_or("Missing clip ID")?
        .to_str()
        .map_err(|e| e.to_string())?
        .to_owned();
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("Expected annotation pixels".into());
    };
    let bytes = body.clone();
    let annotation = tauri::async_runtime::spawn_blocking(move || Annotation::decode(bytes))
        .await
        .map_err(|e| e.to_string())??;
    update_annotation(app, &state, id, Some(annotation)).await
}

#[tauri::command]
pub async fn remove_annotation(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AnnotationUpdate, String> {
    update_annotation(app, &state, id, None).await
}

#[tauri::command]
pub async fn get_image_text(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<crate::storage::ImageTextLine>, String> {
    with_reader(&state, move |storage| storage.get_image_text(&id)).await
}

#[tauri::command]
pub async fn get_clip_html(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    with_reader(&state, move |storage| {
        storage.get_clip_html(&id).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_clip(
    state: State<'_, AppState>,
    qr_priority: State<'_, QrPriority>,
    id: String,
    for_actions: Option<bool>,
) -> Result<Option<FrontendClipDetail>, String> {
    let rules = state.link_rules.lock().unwrap().clone();
    let settings = state.settings.get();
    let requested_id = id.clone();
    let detail = with_reader(&state, move |storage| {
        let mut detail = storage.get_detail(&id)?;
        if let Some(detail) = detail.as_mut() {
            if for_actions == Some(true) && (detail.truncated || detail.original_text.is_some()) {
                let item = storage
                    .get_by_id(&id)
                    .map_err(|e| e.to_string())?
                    .ok_or("Clip not found")?;
                let content = String::from_utf8(item.content).map_err(|e| e.to_string())?;
                match detail.content_type {
                    ContentType::Text => {
                        detail.text = content;
                        detail.original_text = item.original_text;
                    }
                    ContentType::Files => {
                        detail.file_paths = crate::storage::split_file_paths(&content);
                        detail.text = crate::storage::join_file_paths(&detail.file_paths);
                    }
                    ContentType::Image => return Err("Expected text or files".into()),
                }
                detail.truncated = false;
            }
            detail.qr_text = clean_qr(detail.qr_text.take(), &settings, &rules);
            describe_detail_actions(detail, &rules, &settings.tracking_excluded_domains);
        }
        Ok(detail)
    })
    .await?;
    if detail.as_ref().is_some_and(|detail| detail.qr_pending) {
        qr_priority.request(&requested_id);
    }
    Ok(detail)
}

fn describe_detail_actions(
    detail: &mut FrontendClipDetail,
    rules: &LinkRules,
    excluded_domains: &[String],
) {
    if detail.content_type != ContentType::Text || detail.truncated {
        return;
    }
    if detail.text.len() <= 8192 && detail.text.contains(['\r', '\n', '\u{2028}']) {
        let joined = crate::paste::join_wrapped_lines(&detail.text);
        detail.joined_text = (joined != detail.text).then_some(joined);
    }
    if let Some(original) = &detail.original_text {
        let cleaned = rules.clean_links(original, excluded_domains);
        if cleaned.text == detail.text {
            detail.report_sites = cleaned.sites;
            detail.report_params = rules.report_params(&cleaned.removed);
            detail.removed_tracking = cleaned.removed;
        }
    }
    let cleaned = rules.clean_shared_text(&detail.text);
    detail.cleaned_text = (cleaned != detail.text).then_some(cleaned);
}

#[tauri::command]
pub async fn decode_qr_code(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let storage = state.storage.clone();
    let content =
        tauri::async_runtime::spawn_blocking(move || ClipStorage::decode_qr(&storage, &id))
            .await
            .map_err(|e| e.to_string())??;
    let settings = state.settings.get();
    let rules = state.link_rules.lock().unwrap().clone();
    Ok(clean_qr(content, &settings, &rules))
}

#[tauri::command]
pub async fn get_image_qr(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<crate::storage::ImageQrState>, String> {
    let mut result = with_reader(&state, move |storage| storage.image_qr_state(&id)).await?;
    if let Some(result) = result.as_mut() {
        let settings = state.settings.get();
        let rules = state.link_rules.lock().unwrap().clone();
        result.qr_text = clean_qr(result.qr_text.take(), &settings, &rules);
    }
    Ok(result)
}

fn clean_qr(content: Option<String>, settings: &Settings, rules: &LinkRules) -> Option<String> {
    if !settings.clean_tracking_links {
        return content;
    }
    content.map(|text| rules.clean_qr_content(text, &settings.tracking_excluded_domains))
}

#[tauri::command]
pub async fn recent_source_apps(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    with_reader(&state, |storage| {
        storage.recent_source_apps().map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_app_icon(
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<String>, String> {
    with_reader(&state, move |storage| {
        storage.app_icon(&name).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_preview_highlights(
    state: State<'_, AppState>,
    id: String,
    query: String,
) -> Result<crate::storage::PreviewHighlights, String> {
    with_reader(&state, move |storage| {
        storage
            .get_preview_highlights(&id, &query)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn search_clips(
    state: State<'_, AppState>,
    query: String,
    pinned_only: Option<bool>,
    filter: Option<String>,
    source_app: Option<String>,
) -> Result<Vec<FrontendClipItem>, String> {
    let filter = ClipFilter::from_optional(filter.as_deref())?;
    with_reader(&state, move |storage| {
        let items = storage
            .search_clip_previews_filtered(
                &query,
                filter,
                source_app.as_deref(),
                pinned_only.unwrap_or(false),
            )
            .map_err(|e| e.to_string())?;
        Ok(items
            .into_iter()
            .map(FrontendClipItem::from_preview)
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn toggle_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    is_pinned: bool,
) -> Result<(), String> {
    batch_toggle_pin(app, state, vec![id], is_pinned, None)
        .await
        .map(|_| ())
}

#[tauri::command]
pub async fn delete_clip(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let deleted_at = with_storage(state.storage.clone(), move |storage| {
        storage.delete(&id).map_err(|e| e.to_string())
    })
    .await?;
    let storage = state.storage.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(crate::storage::UNDO_DURATION).await;
        tauri::async_runtime::spawn_blocking(move || {
            let mut storage = storage.lock().unwrap();
            if storage.deleted.as_ref().is_some_and(|d| d.at == deleted_at) {
                if let Err(e) = storage.expire_delete() {
                    log::error!("Discard deleted files: {e}");
                }
            }
        });
    });
    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn undo_delete_clip(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let settings = state.settings.clone();
    let merged = with_storage(state.storage.clone(), move |storage| {
        storage
            .undo_delete(&id, settings.get().max_history_items)
            .map_err(|e| e.to_string())
    })
    .await?;
    update_tray_menu(&app);
    Ok(merged)
}

pub(crate) fn settings_dialog<T>(
    window: &tauri::WebviewWindow,
    action: impl FnOnce(&tauri::WebviewWindow) -> Result<T, String>,
) -> Result<T, String> {
    crate::window::with_quickbar_dialog(window.app_handle(), action)
}

#[tauri::command]
pub async fn choose_settings_path(
    window: tauri::WebviewWindow,
    purpose: String,
    title: Option<String>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        settings_dialog(&window, |parent| {
            let builder = parent.dialog().file().set_parent(parent);
            let selected = match purpose.as_str() {
                "location" => builder
                    .set_title(title.ok_or("Missing dialog title")?)
                    .blocking_pick_folder(),
                "export" => builder
                    .set_file_name("clipleaf-favorites.json")
                    .add_filter("JSON", &["json"])
                    .blocking_save_file(),
                "import" => builder.add_filter("JSON", &["json"]).blocking_pick_file(),
                _ => return Err("Invalid dialog purpose".into()),
            };
            selected
                .map(|file| {
                    file.into_path()
                        .map_err(|error| error.to_string())?
                        .into_os_string()
                        .into_string()
                        .map_err(|_| "Invalid path encoding".to_string())
                })
                .transpose()
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn count_expired_clips(state: State<'_, AppState>, days: u16) -> Result<usize, String> {
    with_reader(&state, move |storage| {
        storage.count_expired(days).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.get())
}

#[tauri::command]
pub async fn check_clipboard_permission(state: State<'_, AppState>) -> Result<(), String> {
    if state.settings.get().capture_paused {
        return Ok(());
    }
    read_clipboard_text().await.map(|_| ())
}

#[tauri::command]
pub async fn check_accessibility_permission() -> Result<AccessibilityInfo, String> {
    Ok(crate::accessibility::info())
}

#[tauri::command]
pub async fn open_accessibility_settings(app: AppHandle) -> Result<(), String> {
    crate::accessibility::request_access(&app)
}

#[tauri::command]
pub async fn clear_non_pinned_history(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    log::info!("Clearing non-pinned clipboard history (user requested)");
    let handle = app.clone();
    let (removed, wal_truncated) = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let images = handle.state::<crate::storage::clip_images::ImageReader>();
        let _settings = state.settings_write_lock.lock().unwrap();
        let _queries = state.query_reader.lock().unwrap();
        let storage = state.storage.lock().unwrap();
        let _images = images.connection.lock().unwrap();
        state
            .capture_generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let Some(stop) = state.ecopaste_import.lock().unwrap().as_ref() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        storage.clear_non_pinned().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state.icon_cache.clear();
    update_tray_menu(&app);

    if let Err(e) = app.emit("history-cleared", removed) {
        log::error!("Failed to emit history-cleared event: {}", e);
    }

    if wal_truncated {
        return Ok(None);
    }
    log::warn!("History cleared, but another connection kept the WAL from being truncated");
    Ok(Some(
        "History was cleared, but another program is reading the database, so the deleted items \
         remain in its write-ahead log. Close that program and clear history again."
            .to_string(),
    ))
}

#[tauri::command]
pub async fn copy_to_system_clipboard(
    app: AppHandle,
    clip_id: String,
    action: String,
) -> Result<crate::paste::UseOutcome, String> {
    let action = crate::paste::ClipAction::try_from(action.as_str())?;
    crate::paste::copy_clip_to_clipboard_internal(
        &app,
        &clip_id,
        action,
        Some(crate::window::QuickBarSession::opened()?),
    )
    .await
}

#[tauri::command]
pub async fn read_clipboard_text() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("Failed to create clipboard: {e}"))?;
        match clipboard.get_text() {
            Ok(text) if text.len() > crate::paste::MAX_MERGE_BYTES => {
                Err("Merge exceeds the 50 MB content limit".into())
            }
            Ok(text) => Ok(text),
            Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
            Err(error) => Err(error.to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn copy_plain_text(state: State<'_, AppState>, text: String) -> Result<(), String> {
    let _operation = state
        .clipboard_use_lock
        .try_lock()
        .map_err(|_| "A clipboard operation is already running".to_string())?;
    let writer =
        crate::paste::ClipboardWriter::new(&state, Some(crate::window::QuickBarSession::opened()?));
    tauri::async_runtime::spawn_blocking(move || writer.text(&text))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_clip_text(state: State<'_, AppState>, id: String) -> Result<String, String> {
    crate::paste::preview_clip_text(state.inner(), id).await
}

#[tauri::command]
pub async fn use_draft(
    app: AppHandle,
    state: State<'_, AppState>,
    text: Option<String>,
    mode: crate::paste::PasteMode,
    cells: Option<Vec<Vec<String>>>,
    plain: Option<bool>,
) -> Result<crate::paste::UseOutcome, String> {
    crate::paste::use_draft(
        &app,
        state.inner(),
        text,
        mode,
        cells,
        plain.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub async fn use_file_selection(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    mode: crate::paste::PasteMode,
    indices: Vec<usize>,
) -> Result<crate::paste::UseOutcome, String> {
    crate::paste::use_clips(
        &app,
        state.inner(),
        crate::paste::UseRequest {
            ids: vec![id],
            mode,
            plain: false,
            action: crate::paste::ClipAction::Files(Some(indices)),
        },
    )
    .await
}

#[tauri::command]
pub async fn paste_clip(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    mode: crate::paste::PasteMode,
    plain: bool,
    action: Option<String>,
    template_text: Option<String>,
) -> Result<crate::paste::UseOutcome, String> {
    crate::paste::use_clips(
        &app,
        state.inner(),
        crate::paste::UseRequest {
            ids: vec![id],
            mode,
            plain,
            action: match template_text {
                Some(text) => crate::paste::ClipAction::Template(text),
                None => crate::paste::ClipAction::try_from(action.as_deref().unwrap_or("copy"))?,
            },
        },
    )
    .await
}

#[tauri::command]
pub async fn preview_table_cells(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    crate::paste::preview_table_cells(state.inner(), ids).await
}

#[tauri::command]
pub async fn paste_clips(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    mode: crate::paste::PasteMode,
    layout: Option<crate::paste::TableLayout>,
    separator: Option<String>,
    bundle_files: Option<bool>,
) -> Result<crate::paste::UseOutcome, String> {
    crate::paste::use_clips(
        &app,
        state.inner(),
        crate::paste::UseRequest {
            ids,
            mode,
            plain: true,
            action: if bundle_files == Some(true) {
                crate::paste::ClipAction::Files(None)
            } else {
                crate::paste::ClipAction::Merge(layout, separator)
            },
        },
    )
    .await
}

#[tauri::command]
pub async fn set_clip_label(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    label: Option<String>,
) -> Result<Option<String>, String> {
    let previous = with_storage(state.storage.clone(), move |storage| {
        storage
            .set_clip_label(&id, label)
            .map_err(|e| e.to_string())
    })
    .await?;

    update_tray_menu(&app);
    Ok(previous)
}

#[tauri::command]
pub async fn undo_clip_label(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    label: Option<String>,
    expected: Option<String>,
) -> Result<bool, String> {
    let changed = with_storage(state.storage.clone(), move |storage| {
        storage
            .undo_clip_label(&id, label, expected.as_deref())
            .map_err(|e| e.to_string())
    })
    .await?;
    if changed {
        update_tray_menu(&app);
    }
    Ok(changed)
}

pub(crate) fn validate_edit(content: &str, max_bytes: usize) -> Result<(), String> {
    if content.trim().is_empty() {
        return Err("Content cannot be empty".to_string());
    }
    if content.len() > crate::storage::MAX_TEXT_DETAIL_BYTES {
        return Err("Clip exceeds the 1 MiB safe editing limit".into());
    }
    if content.len() > max_bytes {
        return Err(format!(
            "Content exceeds max text limit ({max_bytes} bytes)"
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn update_clip_content(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    content: String,
) -> Result<(), String> {
    validate_edit(&content, state.settings.get().max_text_bytes)?;
    let tracker = state.sync.tracker.clone();
    let updated = with_storage(state.storage.clone(), move |storage| {
        let updated = storage.update_text_content(&id, &content)?;
        if updated {
            tracker.edited(&id);
        }
        Ok(updated)
    })
    .await?;
    if !updated {
        return Err("Clip not found or cannot be edited".to_string());
    }

    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn create_pinned_clip(
    app: AppHandle,
    state: State<'_, AppState>,
    content: String,
    label: Option<String>,
) -> Result<FrontendClipItem, String> {
    validate_edit(&content, state.settings.get().max_text_bytes)?;
    let preview = with_storage(state.storage.clone(), move |storage| {
        storage
            .create_pinned_text(&content, label)
            .map_err(|e| e.to_string())
    })
    .await?;

    crate::usage::record(&app, crate::usage::Metric::Favorite);
    update_tray_menu(&app);
    Ok(FrontendClipItem::from_preview(preview))
}

#[tauri::command]
pub async fn batch_toggle_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    is_pinned: bool,
    restore_order: Option<Vec<String>>,
) -> Result<usize, String> {
    if ids.len() > MAX_BATCH_IDS {
        return Err(format!(
            "Cannot process more than {MAX_BATCH_IDS} clips at once"
        ));
    }
    let settings = state.settings.clone();
    let (changed, removed) = with_storage(state.storage.clone(), move |storage| {
        let limit = settings.get().max_history_items;
        match restore_order {
            Some(order) if is_pinned => storage.update_favorites(&ids, true, limit, Some(&order)),
            _ => storage.batch_update_pin(&ids, is_pinned, limit),
        }
        .map_err(|e| e.to_string())
    })
    .await?;

    crate::clipboard::emit_history_trimmed(&app, removed);
    if changed > 0 && is_pinned {
        crate::usage::record(&app, crate::usage::Metric::Favorite);
    }
    update_tray_menu(&app);
    Ok(changed)
}

#[tauri::command]
pub async fn batch_delete_clips(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    if ids.len() > MAX_BATCH_IDS {
        return Err(format!(
            "Cannot process more than {MAX_BATCH_IDS} clips at once"
        ));
    }
    with_storage(state.storage.clone(), move |storage| {
        storage.batch_delete(&ids).map_err(|e| e.to_string())
    })
    .await?;

    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn open_clip_url(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let url = with_reader(&state, move |storage| {
        let item = storage
            .get_by_id(&id)
            .map_err(|e| e.to_string())?
            .filter(|item| item.content_type == ContentType::Text)
            .ok_or("Text clip not found")?;
        String::from_utf8(item.content).map_err(|e| e.to_string())
    })
    .await?;
    open_url(app, url).await
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let trimmed = url.trim();
    if !crate::links::is_web_url(trimmed) {
        return Err("Only http:// and https:// URLs can be opened".to_string());
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|e| format!("Failed to open URL: {e}"))
}

#[tauri::command]
pub async fn reveal_in_folder(paths: Vec<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if paths.is_empty()
            || paths
                .iter()
                .any(|path| !std::path::Path::new(path).exists())
        {
            return Err("File or folder no longer exists".to_string());
        }
        tauri_plugin_opener::reveal_items_in_dir(paths)
            .map_err(|e| format!("Failed to reveal file: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn move_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    after: Option<String>,
) -> Result<(), String> {
    with_storage(state.storage.clone(), move |storage| {
        storage
            .move_pinned(&id, after.as_deref())
            .map_err(|e| e.to_string())
    })
    .await?;

    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn reorder_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    direction: String,
) -> Result<(), String> {
    with_storage(state.storage.clone(), move |storage| {
        storage
            .reorder_pinned(&id, direction.as_str())
            .map_err(|e| e.to_string())
    })
    .await?;

    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn hide_quickbar(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let foreground_store = state.quickbar_foreground_window.clone();
    let app_for_action = app.clone();
    crate::window::run_action_on_main_thread(&app, "hide_quickbar", move || {
        crate::window::hide_quickbar_and_restore(&app_for_action, &foreground_store)
    })
}

#[tauri::command]
pub async fn show_quickbar(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let foreground_store = state.quickbar_foreground_window.clone();
    let panel_store = state.quickbar_panel.clone();

    let app_for_action = app.clone();
    crate::window::run_action_on_main_thread(&app, "show_quickbar", move || {
        crate::window::show_quickbar(&app_for_action, &foreground_store, &panel_store)
    })
}

#[tauri::command]
pub async fn set_quickbar_panel(state: State<'_, AppState>, panel: String) -> Result<(), String> {
    let panel = crate::window::QuickBarPanel::try_from(panel.as_str())?;
    crate::window::set_active_quickbar_panel(&state.quickbar_panel, panel);
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<crate::updates::UpdateInfo, String> {
    crate::updates::check(&app).await
}

#[tauri::command]
pub async fn get_update_status(app: AppHandle) -> Result<crate::updates::UpdateInfo, String> {
    Ok(crate::updates::status(&app))
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::updates::install(&app).await
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub async fn complete_onboarding(
    app: AppHandle,
    auto_paste: bool,
    enable_autostart: Option<bool>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_update::complete_onboarding(
            &app,
            app.state::<AppState>().inner(),
            auto_paste,
            enable_autostart,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    settings: Option<serde_json::Map<String, serde_json::Value>>,
) -> Result<crate::settings_update::SettingsUpdateResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_update::update_settings_blocking(
            &app,
            app.state::<AppState>().inner(),
            settings,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_capture_paused(app: AppHandle, paused: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_update::set_capture_paused(&app, &app.state::<AppState>(), Some(paused))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn exclude_source(
    app: AppHandle,
    source_app: String,
    undo: Option<bool>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _guard = state.settings_write_lock.lock().unwrap();
        let mut settings = state.settings.get();
        if undo == Some(true) {
            settings.ignored_apps.retain(|name| name != &source_app);
        } else {
            settings.ignored_apps.push(source_app);
        }
        let settings = settings.validate_and_normalize()?;
        state.settings.save(&app, &settings)?;
        state.settings.set(settings);
        app.emit("settings-changed", ()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_current_data_path(state: State<'_, AppState>) -> Result<String, String> {
    with_storage(state.storage.clone(), |storage| {
        storage
            .data_directory()
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| "Invalid data path".into())
    })
    .await
}

#[tauri::command]
pub async fn disable_global_shortcut(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::shortcuts::disable_shortcuts(&app, state.settings.get())
}

#[tauri::command]
pub async fn enable_global_shortcut(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::shortcuts::enable_shortcuts(
        &app,
        state.settings.get(),
        state.quickbar_foreground_window.clone(),
        state.quickbar_panel.clone(),
    )?;
    app.emit("shortcuts-registered", ())
        .map_err(|e| e.to_string())
}

async fn read_storage<T: Send + 'static>(
    app: AppHandle,
    query: fn(&ClipStorage) -> rusqlite::Result<T>,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _migration = state.settings_write_lock.lock().unwrap();
        ClipStorage::read(&state.storage, query).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_storage_usage(app: AppHandle) -> Result<StorageUsage, String> {
    read_storage(app, ClipStorage::usage).await
}

#[tauri::command]
pub async fn image_cleanup_options(app: AppHandle) -> Result<Vec<ImageCleanup>, String> {
    read_storage(app, |db| db.image_cleanup_options(current_timestamp())).await
}

#[tauri::command]
pub async fn clean_images(
    app: AppHandle,
    older_than_days: u16,
    selected: Vec<crate::storage::image_cleanup::CleanupSelection>,
) -> Result<ImageCleanup, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut removed = Vec::new();
        let result = {
            let _migration = state.settings_write_lock.lock().unwrap();
            let _queries = state.query_reader.lock().unwrap();
            ClipStorage::clean_images(&state.storage, older_than_days, current_timestamp(), &mut removed, &selected)
        };
        if !removed.is_empty() {
            update_tray_menu(&app);
            app.emit("clips-used", serde_json::json!({"changed": 0, "removed": removed}))
                .map_err(|e| e.to_string())?;
        }
        let (cleanup, truncated) = result.map_err(|e| e.to_string())?;
        if !truncated {
            log::warn!("Images cleared, but another connection kept the WAL from being truncated");
            let (title, message) = if state.settings.get().locale == "zh-CN" {
                ("图片已清理", "其他程序正在读取数据库，日志文件中可能还留有已删除的图片。请关闭该程序后再清理一次。")
            } else {
                ("Images cleared", "Another program is reading the database. Its journal may still contain deleted images. Close that program and run image cleanup again.")
            };
            crate::notify_issue(&app, title, message);
        }
        Ok(cleanup)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_old_backups(
    state: State<'_, AppState>,
) -> Result<Vec<crate::storage::BackupFile>, String> {
    with_storage(state.storage.clone(), |storage| {
        storage.old_backups().map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn delete_old_backups(state: State<'_, AppState>) -> Result<usize, String> {
    with_storage(state.storage.clone(), |storage| {
        storage.delete_old_backups().map_err(|e| e.to_string())
    })
    .await
}

#[derive(serde::Serialize, ts_rs::TS)]
#[ts(export)]
pub struct ExportResult {
    exported: usize,
    skipped: usize,
}

#[tauri::command]
pub async fn export_favorites(
    state: State<'_, AppState>,
    path: String,
) -> Result<ExportResult, String> {
    let reader = state.query_reader.clone();
    let (exported, skipped) = tauri::async_runtime::spawn_blocking(move || {
        let (items, skipped) = reader
            .lock()
            .unwrap()
            .pinned_for_export()
            .map_err(|e| e.to_string())?;
        let exported = items.len();
        FavoritesFile::write(items, std::path::Path::new(&path))?;
        Ok::<_, String>((exported, skipped))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(ExportResult { exported, skipped })
}

#[derive(serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportResult {
    imported: usize,
    skipped: usize,
}

#[tauri::command]
pub async fn import_favorites(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<ImportResult, String> {
    let storage = state.storage.clone();
    let (imported, skipped) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read {path}: {e}"))?;
        let file: FavoritesFile = serde_json::from_slice(&bytes)
            .map_err(|e| format!("{path} is not a ClipLeaf favorites file: {e}"))?;
        drop(bytes);
        let items = file.decode()?;
        storage.lock().unwrap().import_items(items)
    })
    .await
    .map_err(|e| e.to_string())??;
    if imported > 0 {
        update_tray_menu(&app);
        let _ = app.emit("clips-used", ());
    }
    Ok(ImportResult { imported, skipped })
}

#[tauri::command]
pub async fn get_diagnostics(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let usage = get_storage_usage(app.clone()).await?;
    crate::diagnostics::report(&app, &state.settings.get(), &usage)
}

#[tauri::command]
pub async fn open_feedback_email(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let mut email = url::Url::parse("mailto:me@rustypiano.com").map_err(|e| e.to_string())?;
    email.set_query(Some(if state.settings.get().locale == "zh-CN" {
        "subject=ClipLeaf 使用反馈"
    } else {
        "subject=ClipLeaf feedback"
    }));
    app.opener()
        .open_url(email.as_str(), None::<&str>)
        .map_err(|e| format!("Failed to open email client: {e}"))
}

#[tauri::command]
pub async fn open_licenses(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let path = app
        .path()
        .resolve(
            "licenses/third-party.html",
            tauri::path::BaseDirectory::Resource,
        )
        .map_err(|e| e.to_string())?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Failed to open third-party licenses: {e}"))
}

#[tauri::command]
pub async fn open_log_folder(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let log_dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(log_dir.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Failed to open the log folder: {e}"))
}

#[tauri::command]
pub async fn open_folder(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    app.opener()
        .open_path(&path, None::<&str>)
        .map_err(|e| format!("Failed to open folder: {e}"))
}

#[tauri::command]
pub async fn migrate_data_location(
    app: AppHandle,
    source_path: String,
    new_path: String,
    delete_old: bool,
) -> Result<Option<String>, String> {
    app.state::<AppState>()
        .sync
        .migrate(&app, source_path, new_path, delete_old)
        .await
}
