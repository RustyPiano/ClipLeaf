use crate::{
    commands::{validate_edit, with_storage},
    tray::update_tray_menu,
    AppState,
};
use std::path::Path;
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
) -> Result<(), String> {
    let tracker = state.sync.tracker.clone();
    with_storage(state.storage.clone(), move |storage| {
        storage.undo_text_edit(&id, &expected, previous.as_deref())?;
        tracker.edited(&id);
        Ok(())
    })
    .await?;
    update_tray_menu(&app);
    Ok(())
}

#[cfg(target_os = "macos")]
fn thumbnail(path: &Path) -> Option<String> {
    use objc2_core_foundation::{
        CFBoolean, CFDictionary, CFMutableData, CFNumber, CFString, CFType, CFURL,
    };
    use objc2_image_io::{
        kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
        kCGImageSourceThumbnailMaxPixelSize, CGImageDestination, CGImageSource,
    };
    let url = CFURL::from_file_path(path)?;
    let data = CFMutableData::new(None, 0)?;
    let limit = CFNumber::new_i32(960);
    let png = CFString::from_static_str("public.png");
    unsafe {
        let source = CGImageSource::with_url(&url, None)?;
        let keys: [&CFString; 3] = [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ];
        let values: [&CFType; 3] = [
            CFBoolean::new(true).as_ref(),
            CFBoolean::new(true).as_ref(),
            limit.as_ref(),
        ];
        let options = CFDictionary::from_slices(&keys, &values);
        let image = source.thumbnail_at_index(0, Some(options.as_opaque()))?;
        let dest = CGImageDestination::with_data(&data, &png, 1, None)?;
        dest.add_image(&image, None);
        if !dest.finalize() {
            return None;
        }
    }
    Some(crate::storage::png_data_url(&data.to_vec()))
}

#[cfg(not(target_os = "macos"))]
fn thumbnail(path: &Path) -> Option<String> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut thumb = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .thumbnail(960, 960);
    thumb.apply_orientation(orientation);
    Some(crate::storage::png_data_url(
        &crate::clipboard::encode_png(&thumb).ok()?,
    ))
}

#[derive(Default, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileInfo {
    bytes: Option<u64>,
    thumbnail: Option<String>,
}

#[tauri::command]
pub async fn file_info(state: State<'_, AppState>, id: String) -> Result<Vec<FileInfo>, String> {
    let paths = with_storage(state.query_reader.clone(), move |storage| {
        let detail = storage.get_detail(&id)?.ok_or("Clip not found")?;
        Ok(detail.file_paths)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || {
        let local = crate::file_preview::local_files()?;
        Ok(paths
            .iter()
            .map(|value| {
                let path = Path::new(value);
                if !local(path) {
                    return FileInfo::default();
                }
                let Ok(meta) = path.symlink_metadata() else {
                    return FileInfo::default();
                };
                if !meta.is_file() {
                    return FileInfo::default();
                }
                let photo = if paths.len() == 1 && crate::photos::is_photo(value) {
                    thumbnail(path)
                } else {
                    None
                };
                FileInfo {
                    bytes: Some(meta.len()),
                    thumbnail: photo,
                }
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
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
