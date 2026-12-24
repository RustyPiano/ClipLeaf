use crate::{
    commands::{validate_edit, with_storage},
    tray::update_tray_menu,
    AppState,
};
use tauri::{AppHandle, State};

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
) -> Result<(), String> {
    let session = crate::window::QuickBarSession::opened()?;
    let output = state.file_output.lock().unwrap().clone();
    let reader = state.query_reader.clone();
    let paths = tauri::async_runtime::spawn_blocking(move || {
        let item = reader
            .lock()
            .unwrap()
            .get_for_merge(&id, crate::paste::MAX_MERGE_BYTES)
            .map_err(|e| e.to_string())?
            .ok_or("Clip not found")?;
        crate::paste::selected_files(&output, &[item], Some(&indices))
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::sequence::start_files(app, state, session, paths).await
}
