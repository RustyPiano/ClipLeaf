use crate::{
    commands::{validate_edit, with_storage},
    tray::update_tray_menu,
    AppState,
};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn save_plain_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    content: String,
) -> Result<String, String> {
    let settings = state.settings.get();
    validate_edit(&content, settings.max_text_bytes)?;
    let (created, removed) = with_storage(state.storage.clone(), move |storage| {
        storage
            .save_plain_copy(&id, &content, settings.max_history_items)
            .map_err(|e| e.to_string())
    })
    .await?;
    crate::clipboard::emit_history_trimmed(&app, removed);
    update_tray_menu(&app);
    Ok(created)
}

#[tauri::command]
pub async fn undo_text_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    expected: String,
    previous: Option<String>,
    pinned: bool,
    label: Option<String>,
) -> Result<(), String> {
    let tracker = state.sync.tracker.clone();
    with_storage(state.storage.clone(), move |storage| {
        storage.undo_text_edit(
            &id,
            &expected,
            previous.as_deref(),
            pinned,
            label.as_deref(),
        )?;
        tracker.edited(&id);
        Ok(())
    })
    .await?;
    update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn start_file_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    indices: Vec<usize>,
    without_location: bool,
) -> Result<(), String> {
    let cache = if without_location {
        Some(app.path().app_cache_dir().map_err(|e| e.to_string())?)
    } else {
        None
    };
    let paths = with_storage(state.query_reader.clone(), move |storage| {
        let item = storage
            .get_for_merge(&id, crate::paste::MAX_MERGE_BYTES)
            .map_err(|e| e.to_string())?
            .ok_or("Clip not found")?;
        crate::paste::selected_files(&[item], Some(indices))
    })
    .await?;
    let paths = if let Some(dir) = cache {
        tauri::async_runtime::spawn_blocking(move || {
            crate::photos::copies_without_location(&paths, &dir)
        })
        .await
        .map_err(|e| e.to_string())??
    } else {
        paths
    };
    crate::sequence::start_files(app, state, paths).await
}
