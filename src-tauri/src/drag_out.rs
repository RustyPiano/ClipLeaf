#[cfg(windows)]
pub(crate) mod watchdog;

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{mpsc, Mutex},
};

use drag::DragResult;
use tauri::{AppHandle, State, WebviewWindow};

use crate::{
    output,
    storage::{self, ClipStorage, ContentType},
    window, AppState,
};

struct DragFiles {
    paths: Vec<PathBuf>,
    icon: Vec<u8>,
}

fn unique_name(name: &str, used: &mut HashSet<String>) -> Result<String, String> {
    let extension = storage::output_extension(name)?;
    let stem = &name[..name.len() - extension.len() - 1];
    if name.len() > 255 || !matches!(extension, "png" | "txt") {
        return Err("Invalid output filename".into());
    }
    let mut candidate = name.to_owned();
    let mut number = 2;
    while !used.insert(candidate.to_lowercase()) {
        let suffix = format!(" {number}.{extension}");
        let end = stem.floor_char_boundary(255 - suffix.len());
        candidate = format!("{}{suffix}", &stem[..end]);
        number += 1;
    }
    Ok(candidate)
}

fn prepare(
    storage: &Mutex<ClipStorage>,
    source_id: &str,
    items: Vec<(String, Option<String>)>,
    output: &crate::photos::FileOutput,
) -> Result<DragFiles, String> {
    if !items.iter().any(|(id, _)| id == source_id) {
        return Err("Missing drag source".into());
    }
    let mut used = HashSet::new();
    let mut groups = vec![Vec::new(); items.len()];
    for ((id, name), group) in items.iter().zip(&mut groups) {
        if name.is_some() {
            continue;
        }
        let item = output::source(storage, id)?;
        let paths = crate::paste::selected_files(output, &[item], None)?;
        for path in paths {
            let path = PathBuf::from(path);
            if !path.is_absolute() || !path.try_exists().map_err(|e| e.to_string())? {
                return Err("File or folder no longer exists".into());
            }
            if let Some(name) = path.file_name() {
                used.insert(name.to_string_lossy().to_lowercase());
            }
            group.push(path);
        }
    }
    let mut icon = None;
    for ((id, name), group) in items.into_iter().zip(&mut groups) {
        let Some(name) = name else { continue };
        let item = output::source(storage, &id)?;
        let path = output::generate_file(storage, &item, &unique_name(&name, &mut used)?)?;
        if id == source_id && item.content_type == ContentType::Image {
            let thumbnail = match item.annotation {
                Some(annotation) => Some(annotation.thumbnail),
                None => item.thumbnail,
            };
            icon = Some(match thumbnail.filter(|bytes| !bytes.is_empty()) {
                Some(bytes) => bytes,
                None => {
                    let png = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let image = image::load_from_memory(&png).map_err(|e| e.to_string())?;
                    crate::clipboard::image_thumbnail(&image, &png)?
                }
            });
        }
        group.push(path);
    }
    Ok(DragFiles {
        paths: groups.into_iter().flatten().collect(),
        icon: icon.unwrap_or_else(|| include_bytes!("../icons/32x32.png").to_vec()),
    })
}

fn start(
    window: &WebviewWindow,
    files: DragFiles,
    send: mpsc::Sender<Result<DragResult, String>>,
) -> Result<(), String> {
    #[cfg(windows)]
    let _watch = watchdog::start()?;
    #[cfg(windows)]
    let held = watchdog::left_pressed();
    #[cfg(target_os = "macos")]
    let held = objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0;
    #[cfg(any(windows, target_os = "macos"))]
    if !held {
        return send.send(Ok(DragResult::Cancel)).map_err(|e| e.to_string());
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let window = &window.gtk_window().map_err(|e| e.to_string())?;
    drag::start_drag(
        window,
        drag::DragItem::Files(files.paths),
        drag::Image::Raw(files.icon),
        move |result, _| {
            let _ = send.send(Ok(result));
        },
        drag::Options::default(),
    )
    .map_err(|e| e.to_string())
}

fn hide_after_drag(result: &DragResult) -> bool {
    matches!(result, DragResult::Dropped)
}

fn drag_files(window: &WebviewWindow, files: DragFiles) -> Result<DragResult, String> {
    let (send, receive) = mpsc::channel();
    let source = window.clone();
    window
        .run_on_main_thread(move || {
            if let Err(error) = start(&source, files, send.clone()) {
                let _ = send.send(Err(error));
            }
        })
        .map_err(|e| e.to_string())?;
    receive.recv().map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
fn application_bundle() -> Result<Option<PathBuf>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let Some(directory) = exe.parent().filter(|path| path.ends_with("Contents/MacOS")) else {
        return Ok(None);
    };
    Ok(directory
        .ancestors()
        .nth(2)
        .filter(|path| path.extension().is_some_and(|ext| ext == "app"))
        .map(PathBuf::from))
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn accessibility_guide_info(
    state: State<'_, AppState>,
) -> Result<(String, bool, crate::accessibility::AccessibilityInfo), String> {
    let info = crate::accessibility::info();
    let draggable = info.pane == crate::accessibility::PermissionPane::Accessibility
        && application_bundle()?.is_some();
    Ok((state.settings.get().locale, draggable, info))
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn drag_application(window: WebviewWindow) -> Result<(), String> {
    if window.label() != window::ACCESSIBILITY_WINDOW_LABEL
        || crate::accessibility::pane() != crate::accessibility::PermissionPane::Accessibility
    {
        return Err("Unexpected drag source".into());
    }
    let files = DragFiles {
        paths: vec![application_bundle()?.ok_or("Not running from an app bundle")?],
        icon: include_bytes!("../icons/32x32.png").to_vec(),
    };
    tauri::async_runtime::spawn_blocking(move || drag_files(&window, files))
        .await
        .map_err(|e| e.to_string())??;
    Ok(())
}

#[tauri::command]
pub async fn drag_clips(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
    items: Vec<(String, Option<String>)>,
) -> Result<(), String> {
    let storage = state.storage.clone();
    let output = state.file_output.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        window::with_quickbar_open(
            &app,
            |window| {
                let files = prepare(&storage, &source_id, items, &output)?;
                drag_files(window, files)
            },
            hide_after_drag,
        )?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_support::{memory, test_item};
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn only_a_drop_hides_the_quickbar() {
        assert!(!hide_after_drag(&DragResult::Cancel));
        assert!(hide_after_drag(&DragResult::Dropped));
    }

    #[test]
    fn duplicate_names_respect_existing_numbers_and_utf8_boundaries() {
        let mut used = HashSet::new();
        for expected in ["a.txt", "a 2.txt", "a 3.txt"] {
            assert_eq!(unique_name("a.txt", &mut used).unwrap(), expected);
        }
        assert_eq!(unique_name("A.txt", &mut used).unwrap(), "A 4.txt");
        let long = format!("{}ab.png", "图".repeat(83));
        assert_eq!(unique_name(&long, &mut used).unwrap(), long);
        assert_eq!(
            unique_name(&long, &mut used).unwrap(),
            format!("{} 2.png", "图".repeat(83))
        );
    }

    #[test]
    fn mixed_drag_keeps_original_paths_and_fails_if_any_file_disappears() {
        let mut db = memory();
        let cache = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&cache).unwrap();
        db.attach_outputs(cache.clone()).unwrap();
        let original = cache.join("notes.txt");
        fs::write(&original, b"original").unwrap();
        let paths = storage::encode_file_paths(&[original.to_str().unwrap().into()]);
        let mut files = test_item("files", paths.as_bytes(), 1, false, None);
        files.content_type = ContentType::Files;
        let text = test_item(
            &Uuid::new_v4().to_string(),
            "文字".as_bytes(),
            2,
            false,
            None,
        );
        let png = include_bytes!("../icons/32x32.png");
        let mut image = test_item(&Uuid::new_v4().to_string(), png, 3, false, None);
        image.content_type = ContentType::Image;
        image.thumbnail = Some(png.to_vec());
        for item in [&files, &text, &image] {
            db.insert(item, 10).unwrap();
        }
        let storage = Mutex::new(db);
        let items = vec![
            (text.id.clone(), Some("notes.txt".into())),
            (files.id, None),
            (image.id.clone(), Some("image.png".into())),
        ];
        let output = crate::photos::FileOutput::new(cache.clone());
        let drag = prepare(&storage, &image.id, items.clone(), &output).unwrap();
        assert_eq!(drag.paths[0].file_name().unwrap(), "notes 2.txt");
        assert_eq!(fs::read_to_string(&drag.paths[0]).unwrap(), "文字");
        assert_eq!(drag.paths[1], original);
        assert_eq!(fs::read(&drag.paths[2]).unwrap(), png.as_slice());
        assert_eq!(drag.icon, png.as_slice());
        assert_eq!(output::source(&storage, &text.id).unwrap().timestamp, 2.0);
        fs::remove_file(original).unwrap();
        assert_eq!(
            prepare(&storage, &image.id, items, &output).err().unwrap(),
            "File or folder no longer exists"
        );
        fs::remove_dir_all(cache).unwrap();
    }
}
