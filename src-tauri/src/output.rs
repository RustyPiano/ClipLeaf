mod images;
pub(crate) use images::{check_size, dimensions, dimensions_from_reader};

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

pub(crate) fn image_bytes(item: &ClipItem) -> &[u8] {
    match &item.annotation {
        Some(annotation) => &annotation.png,
        None => &item.content,
    }
}

pub(crate) fn png(item: &ClipItem) -> Result<Cow<'_, [u8]>, String> {
    if item.content_type != ContentType::Image {
        return Err("Expected an image".into());
    }
    let bytes = image_bytes(item);
    if image::guess_format(bytes).map_err(|e| e.to_string())? == image::ImageFormat::Png {
        return Ok(Cow::Borrowed(bytes));
    }
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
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
    let storage = storage.lock().unwrap();
    if item.content_type == ContentType::Image {
        storage.check_annotation(item)?;
    }
    storage.write_output(&item.id, name, &bytes)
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
        if item.content_type == ContentType::Image {
            storage.lock().unwrap().check_annotation(&item)?;
        }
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
    text: Option<String>,
) -> Result<UseOutcome, String> {
    let storage = state.storage.clone();
    paste::use_output(&app, &state, &mode, move |marker| {
        let mut item = source(&storage, &id)?;
        if let Some(text) = text {
            if name.is_none() || item.content_type != ContentType::Text {
                return Err("Expected a text file".into());
            }
            if text.len() > paste::MAX_MERGE_BYTES {
                return Err("Merge exceeds the 50 MB content limit".into());
            }
            item.content = text.into_bytes();
        }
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
    original_bytes: usize,
    original_width: u32,
    original_height: u32,
    jpeg: bool,
    has_transparency: bool,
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

pub(crate) fn invalidate_preview() {
    NEXT.fetch_add(1, Ordering::Relaxed);
    *PREVIEW.lock().unwrap() = None;
}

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
            images::dimensions(image_bytes(&item))?;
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
                    original_bytes: image_bytes(&item).len(),
                    original_width: compressed.original.0,
                    original_height: compressed.original.1,
                    jpeg: compressed.jpeg,
                    has_transparency: compressed.has_transparency,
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
                    original_bytes: 0,
                    original_width: width,
                    original_height: height,
                    jpeg: false,
                    has_transparency: false,
                };
                (ResultImage::Stitched(image.into_rgba8()), preview)
            }
            _ => return Err("Invalid image selection".into()),
        };
        let mut pending = PREVIEW.lock().unwrap();
        check()?;
        *pending = Some(PendingImage { token, ids, image });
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

    use crate::storage::{
        annotations::Annotation,
        test_support::{annotation_body, image_text_counts, memory, seed_image_text, test_item},
        FrontendClipItem,
    };
    use data_encoding::BASE64;
    use image::Rgba;
    use std::fs;

    const PRIVATE: [u8; 4] = [239, 17, 83, 255];

    fn check_color(bytes: &[u8], visible: bool) {
        let image = image::load_from_memory(bytes).unwrap().into_rgba8();
        assert_eq!(image.pixels().any(|p| p.0 == PRIVATE), visible);
    }

    fn check_outputs(storage: &Mutex<ClipStorage>, id: &str, visible: bool) {
        let item = source(storage, id).unwrap();
        let png = png(&item).unwrap();
        check_color(&png, visible);
        assert_eq!(
            crate::qr::decode(&png).unwrap().as_deref(),
            visible.then_some("secret")
        );
        let PreparedClip::Image(data, marker) = PreparedClip::new(&item).unwrap() else {
            panic!("Expected clipboard image");
        };
        assert_eq!(data.bytes.chunks_exact(4).any(|p| p == PRIVATE), visible);
        assert_eq!(
            marker,
            crate::storage::CopyMarker::from_normalized_image_parts(
                data.width,
                data.height,
                &data.bytes
            )
        );
        check_color(&file_content(&item, "png").unwrap(), visible);
        for name in [path_name(item.timestamp).unwrap(), "Screenshot.png".into()] {
            let path = generate_file(storage, &item, &name).unwrap();
            check_color(&fs::read(path).unwrap(), visible);
        }
        let db = storage.lock().unwrap();
        let input = db.processing_source(id).unwrap();
        let compressed =
            images::compress(super::png(&input).unwrap(), 200 * 1024, || Ok(())).unwrap();
        check_color(&compressed.bytes, visible);
        for horizontal in [false, true] {
            let stitched = images::stitch(&[id.into(), id.into()], horizontal, |key| {
                db.processing_source(key)
            })
            .unwrap();
            assert_eq!(stitched.pixels().any(|p| p.0 == PRIVATE), visible);
        }
        let detail = db.get_detail(id).unwrap().unwrap();
        check_color(&db.output_thumbnail(id).unwrap().unwrap(), visible);
        let preview =
            FrontendClipItem::from_preview(db.get_pinned_clip_previews(-1).unwrap().remove(0));
        assert_eq!(preview.has_annotation.unwrap_or(false), !visible);
        assert_eq!(preview.content_bytes, png.len());
        assert!(preview.content.is_empty());
        assert_eq!(detail.image_version, preview.image_version);
        assert_eq!(
            db.get_copy_history(id, 1, None).unwrap().items[0].image_version,
            preview.image_version
        );
        let favorite = db.export_pinned().unwrap().items.remove(0);
        check_color(
            &BASE64.decode(favorite.content.as_bytes()).unwrap(),
            visible,
        );
        check_color(
            &BASE64
                .decode(favorite.thumbnail.unwrap().as_bytes())
                .unwrap(),
            visible,
        );
    }

    #[test]
    fn masking_and_restoring_change_all_outputs_and_invalidate_text_and_cached_files() {
        let mut db = memory();
        let cache = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        db.attach_outputs(cache.clone()).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let qr = image::load_from_memory(&crate::qr::tests::qr_png("secret", false))
            .unwrap()
            .into_rgba8();
        let mut original = RgbaImage::from_pixel(384, 256, Rgba([255; 4]));
        image::imageops::replace(&mut original, &qr, 0, 0);
        image::imageops::replace(
            &mut original,
            &RgbaImage::from_pixel(64, 64, Rgba(PRIVATE)),
            256,
            64,
        );
        let image = DynamicImage::ImageRgba8(original);
        let bytes = encode_png(&image).unwrap();
        let item = ClipItem {
            content_type: ContentType::Image,
            thumbnail: Some(crate::clipboard::image_thumbnail(&image, &bytes).unwrap()),
            ..test_item(&id, &bytes, 1, true, Some(1))
        };
        db.insert(&item, 10).unwrap();
        #[cfg(any(target_os = "macos", windows))]
        let queue = {
            let (sender, receiver) = std::sync::mpsc::channel();
            crate::storage::image_queue::Queue::text(sender)
                .attach(&db)
                .unwrap();
            receiver
        };
        let storage = Mutex::new(db);
        check_outputs(&storage, &id, true);
        let document = r#"{"shapes":[{"type":"mask","color":"black","rect":{"x":0,"y":0,"width":384,"height":256}}],"crop":null}"#;
        let mask = RgbaImage::from_pixel(384, 256, Rgba([23, 23, 23, 255]));
        let annotation = Annotation::decode(annotation_body(document, &mask)).unwrap();
        for edit in [Some(&annotation), None] {
            let visible = edit.is_none();
            let folder = cache.join("exports").join(&id);
            assert!(folder.exists());
            let db = storage.lock().unwrap();
            seed_image_text(&db, &id);
            let update = db.update_annotation(&id, edit).unwrap();
            assert_eq!(image_text_counts(&db, &id), (0, 0));
            #[cfg(any(target_os = "macos", windows))]
            assert_eq!(queue.try_recv().unwrap(), id);
            assert!(!folder.exists());
            assert_eq!(update.has_annotation, !visible);
            assert_eq!(
                update.content_bytes,
                edit.map_or(bytes.len(), |a| a.png.len())
            );
            assert_eq!(
                Some(update.image_version),
                db.get_detail(&id).unwrap().unwrap().image_version
            );
            let source = db.annotation_source(&id).unwrap();
            assert_eq!(source.original, png_data_url(&bytes));
            assert_eq!(source.document.as_deref(), edit.map(|_| document));
            drop(db);
            if !visible {
                assert!(generate_file(&storage, &item, "stale.png").is_err());
                assert!(!folder.exists());
            }
            check_outputs(&storage, &id, visible);
        }
        fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn exports_text_as_utf8_and_converts_imported_jpeg_to_png() {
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
