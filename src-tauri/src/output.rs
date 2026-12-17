mod images;

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};

use image::{DynamicImage, RgbaImage};
use tauri::{AppHandle, State};

use crate::{
    clipboard::encode_png,
    paste::{self, PreparedClip, UseOutcome},
    storage::{png_data_url, ClipItem, ClipStorage, ContentType},
    AppState,
};

pub(crate) fn png(item: &ClipItem) -> Result<Cow<'_, [u8]>, String> {
    if item.content_type != ContentType::Image {
        return Err("Expected an image".into());
    }
    if image::guess_format(&item.content).map_err(|e| e.to_string())? == image::ImageFormat::Png {
        return Ok(Cow::Borrowed(&item.content));
    }
    let image = image::load_from_memory(&item.content).map_err(|e| e.to_string())?;
    encode_png(&image).map(Cow::Owned)
}

pub(crate) fn source(storage: &Mutex<ClipStorage>, id: &str) -> Result<ClipItem, String> {
    storage
        .lock()
        .unwrap()
        .get_by_id(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Clip not found".into())
}

fn file_content<'a>(item: &'a ClipItem, extension: &str) -> Result<Cow<'a, [u8]>, String> {
    match extension {
        "png" => png(item),
        "txt" if item.content_type == ContentType::Text => {
            std::str::from_utf8(&item.content).map_err(|e| e.to_string())?;
            Ok(Cow::Borrowed(&item.content))
        }
        _ => Err("Invalid file type".into()),
    }
}

pub(crate) fn generate_file(
    storage: &Mutex<ClipStorage>,
    item: &ClipItem,
    name: &str,
) -> Result<PathBuf, String> {
    let bytes = file_content(item, crate::storage::output_extension(name)?)?;
    storage.lock().unwrap().write_output(&item.id, name, &bytes)
}

fn path_name(time: f64) -> Result<String, String> {
    let date =
        chrono::DateTime::from_timestamp(time.floor() as i64, 0).ok_or("Invalid copy time")?;
    Ok(date
        .with_timezone(&chrono::Local)
        .format("clipleaf-%Y%m%d-%H%M.png")
        .to_string())
}

fn path_text(path: &Path) -> Result<String, String> {
    let value = path.to_str().ok_or("Invalid file path")?;
    Ok(if value.contains(char::is_whitespace) {
        format!("\"{value}\"")
    } else {
        value.into()
    })
}

#[tauri::command]
pub async fn image_path(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let storage = state.storage.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let storage = storage.lock().unwrap();
        let item = storage
            .get_preview_by_id(&id)
            .map_err(|e| e.to_string())?
            .ok_or("Clip not found")?;
        let name = path_name(item.copied_at.unwrap_or(item.timestamp))?;
        path_text(&storage.output_path(&id, &name)?)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_clip_file(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<bool, String> {
    let storage = state.storage.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let item = source(&storage, &id)?;
        let extension = crate::storage::output_extension(&name)?;
        let bytes = file_content(&item, extension)?;
        let Some(path) = crate::window::save_destination(&app, &name, extension)? else {
            return Ok(false);
        };
        std::fs::write(path, bytes).map_err(|e| format!("Could not save file: {e}"))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn use_clip_file(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    mode: String,
) -> Result<UseOutcome, String> {
    let storage = state.storage.clone();
    paste::use_output(&app, &state, &mode, move |marker| {
        let item = source(&storage, &id)?;
        if let Some(name) = name {
            let path = generate_file(&storage, &item, &name)?;
            paste::write_file(path.to_str().ok_or("Invalid file path")?.into(), marker)
        } else {
            let name = path_name(item.copied_at.unwrap_or(item.timestamp))?;
            let path = generate_file(&storage, &item, &name)?;
            paste::write_plain_text_to_system_clipboard(&path_text(&path)?, marker)
        }
    })
    .await
}

#[derive(serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagePreview {
    token: u32,
    url: String,
    bytes: usize,
    width: u32,
    height: u32,
    original_width: u32,
    original_height: u32,
    jpeg: bool,
}

enum ResultImage {
    File(images::Compressed),
    Stitched(RgbaImage),
}

struct PendingImage {
    token: u32,
    ids: Vec<String>,
    image: ResultImage,
}

static NEXT: AtomicU32 = AtomicU32::new(0);
static PROCESSING: Mutex<()> = Mutex::new(());
static PREVIEW: Mutex<Option<PendingImage>> = Mutex::new(None);

#[tauri::command]
pub async fn prepare_image(
    state: State<'_, AppState>,
    ids: Vec<String>,
    target_kb: Option<usize>,
    horizontal: bool,
) -> Result<ImagePreview, String> {
    let storage = state.storage.clone();
    let token = NEXT.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = PROCESSING.lock().unwrap();
        let check = || {
            if NEXT.load(Ordering::Relaxed) == token {
                Ok(())
            } else {
                Err("Image selection changed".to_string())
            }
        };
        check()?;
        *PREVIEW.lock().unwrap() = None;
        let load = |id: &str| {
            check()?;
            let item = storage.lock().unwrap().processing_source(id)?;
            images::dimensions(&item.content)?;
            Ok::<_, String>(item)
        };
        let (image, preview) = match (ids.as_slice(), target_kb) {
            ([id], Some(kb @ (200 | 500 | 1024))) => {
                let item = load(id)?;
                let compressed = images::compress(png(&item)?, kb * 1024, check)?;
                let mime = if compressed.jpeg { "jpeg" } else { "png" };
                let preview = ImagePreview {
                    token,
                    url: format!(
                        "data:image/{mime};base64,{}",
                        data_encoding::BASE64.encode(&compressed.bytes)
                    ),
                    bytes: compressed.bytes.len(),
                    width: compressed.width,
                    height: compressed.height,
                    original_width: compressed.original.0,
                    original_height: compressed.original.1,
                    jpeg: compressed.jpeg,
                };
                (ResultImage::File(compressed), preview)
            }
            (_, None) if (2..=10000).contains(&ids.len()) => {
                let image = images::stitch(&ids, horizontal, load)?;
                let (width, height) = image.dimensions();
                let image = DynamicImage::ImageRgba8(image);
                let thumbnail = if width.max(height) > 1024 {
                    encode_png(&image.thumbnail(1024, 1024))?
                } else {
                    encode_png(&image)?
                };
                let preview = ImagePreview {
                    token,
                    url: png_data_url(&thumbnail),
                    bytes: 0,
                    width,
                    height,
                    original_width: width,
                    original_height: height,
                    jpeg: false,
                };
                (ResultImage::Stitched(image.into_rgba8()), preview)
            }
            _ => return Err("Invalid image selection".into()),
        };
        check()?;
        *PREVIEW.lock().unwrap() = Some(PendingImage { token, ids, image });
        Ok(preview)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn discard_image(token: u32) {
    let mut pending = PREVIEW.lock().unwrap();
    if pending.as_ref().is_some_and(|p| p.token == token) {
        *pending = None;
    }
}

#[tauri::command]
pub async fn use_image_result(
    app: AppHandle,
    state: State<'_, AppState>,
    token: u32,
    name: Option<String>,
    mode: String,
) -> Result<UseOutcome, String> {
    let storage = state.storage.clone();
    paste::use_output(&app, &state, &mode, move |marker| {
        let result = PREVIEW
            .lock()
            .unwrap()
            .take_if(|p| p.token == token)
            .ok_or("Image selection changed")?;
        match result.image {
            ResultImage::File(file) => {
                let name = name.ok_or("Missing filename")?;
                let expected = if file.jpeg { "jpg" } else { "png" };
                if crate::storage::output_extension(&name)? != expected {
                    return Err("Invalid file type".into());
                }
                let path =
                    storage
                        .lock()
                        .unwrap()
                        .write_output(&result.ids[0], &name, &file.bytes)?;
                paste::write_file(path.to_str().ok_or("Invalid file path")?.into(), marker)
            }
            ResultImage::Stitched(image) => {
                {
                    let storage = storage.lock().unwrap();
                    for id in result.ids {
                        if !storage.has_output_source(&id)? {
                            return Err("Clip not found".into());
                        }
                    }
                }
                PreparedClip::image(image).write(marker, false, || Ok(()))
            }
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_text_as_utf8_and_converts_imported_jpeg_to_png() {
        use crate::storage::test_support::test_item;
        let text = test_item("text", "第一行\nSecond".as_bytes(), 1, false, None);
        assert_eq!(
            file_content(&text, "txt").unwrap().as_ref(),
            text.content.as_slice()
        );
        assert!(file_content(&text, "png").is_err());
        let mut jpeg = std::io::Cursor::new(Vec::new());
        DynamicImage::new_rgb8(4, 3)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let image = ClipItem {
            content_type: ContentType::Image,
            ..test_item("photo", jpeg.get_ref(), 1, false, None)
        };
        let bytes = file_content(&image, "png").unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::Png
        );
        assert_eq!(images::dimensions(&bytes).unwrap(), (4, 3));
    }

    #[test]
    fn terminal_path_is_ascii_and_quotes_folders_with_spaces() {
        let name = path_name(1_797_552_120.75).unwrap();
        assert!(name.is_ascii());
        assert!(name.starts_with("clipleaf-") && name.ends_with(".png"));
        let plain = Path::new("cache").join(&name);
        assert_eq!(path_text(&plain).unwrap(), plain.to_str().unwrap());
        let spaced = Path::new("two words").join(&name);
        assert_eq!(
            path_text(&spaced).unwrap(),
            format!("\"{}\"", spaced.to_str().unwrap())
        );
    }
}
