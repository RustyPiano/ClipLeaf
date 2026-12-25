use lru::LruCache;
use std::num::NonZeroUsize;
use std::sync::Mutex;
use tauri::menu::{IconMenuItemBuilder, MenuBuilder, MenuEvent, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::storage::{join_file_paths, split_file_paths, ClipPreviewItem, ContentType};
use crate::AppState;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_notification::NotificationExt;

pub const TRAY_ICON_SIZE: u32 = 32;
const ICON_CACHE_SIZE: usize = 50;
pub const TRAY_ID: &str = "main";

pub struct TrayI18n {
    pub open_quickbar: &'static str,
    pub install_update: &'static str,
    pub restart_to_update: &'static str,
    pub pinned_header: &'static str,
    pub recent_header: &'static str,
    pub image: &'static str,
    pub clear: &'static str,
    pub pause_capture: &'static str,
    pub resume_capture: &'static str,
    pub settings: &'static str,
    pub quit: &'static str,
}

impl TrayI18n {
    pub fn new(locale: &str) -> Self {
        if locale.starts_with("zh") {
            Self {
                open_quickbar: "打开 ClipLeaf",
                install_update: "安装新版本",
                restart_to_update: "重启以完成更新",
                pinned_header: "收藏",
                recent_header: "最近复制",
                image: "图片",
                clear: "清除未收藏记录…",
                pause_capture: "暂停记录",
                resume_capture: "恢复记录",
                settings: "设置…",
                quit: "退出 ClipLeaf",
            }
        } else {
            Self {
                open_quickbar: "Open ClipLeaf",
                install_update: "Install version",
                restart_to_update: "Restart to Finish Update",
                pinned_header: "Favorites",
                recent_header: "Recent",
                image: "Image",
                clear: "Clear Non-Favorite History…",
                pause_capture: "Pause Recording",
                resume_capture: "Resume Recording",
                settings: "Settings…",
                quit: "Quit ClipLeaf",
            }
        }
    }
}

pub struct TrayIconCache {
    cache: Mutex<LruCache<String, tauri::image::Image<'static>>>,
}

impl TrayIconCache {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(LruCache::new(NonZeroUsize::new(ICON_CACHE_SIZE).unwrap())),
        }
    }

    fn for_item(
        &self,
        item: &ClipPreviewItem,
        storage: &Mutex<crate::storage::ClipStorage>,
    ) -> rusqlite::Result<Option<tauri::image::Image<'static>>> {
        if item.content_type != ContentType::Image {
            return Ok(None);
        }
        if let Some(icon) = self.cache.lock().unwrap().get(&item.id) {
            return Ok(Some(icon.clone()));
        }

        let bytes = storage.lock().unwrap().output_thumbnail(&item.id)?;
        Ok(bytes
            .as_deref()
            .and_then(|data| self.create(&item.id, data)))
    }

    fn create(&self, id: &str, content: &[u8]) -> Option<tauri::image::Image<'static>> {
        let img = image::load_from_memory(content)
            .map_err(|e| log::warn!("Failed to decode image for clip {}: {}", id, e))
            .ok()?;
        let (orig_width, orig_height) = (img.width(), img.height());
        let min_side = orig_width.min(orig_height);
        let scale = TRAY_ICON_SIZE as f32 / min_side as f32;

        let new_width = (orig_width as f32 * scale) as u32;
        let new_height = (orig_height as f32 * scale) as u32;

        let rgba = img
            .resize_exact(new_width, new_height, image::imageops::FilterType::Lanczos3)
            .to_rgba8()
            .into_raw();
        let icon = tauri::image::Image::new_owned(rgba, new_width, new_height);

        self.cache.lock().unwrap().put(id.to_string(), icon.clone());

        Some(icon)
    }

    fn invalidate(&self, id: &str) {
        self.cache.lock().unwrap().pop(id);
    }

    pub fn clear(&self) {
        self.cache.lock().unwrap().clear();
        log::info!("Icon cache cleared");
    }
}

pub fn truncate_content(
    content: &[u8],
    content_type: &ContentType,
    max_len: usize,
    i18n: &TrayI18n,
) -> String {
    if *content_type == ContentType::Image {
        return i18n.image.to_string();
    }
    let text = String::from_utf8_lossy(content);
    let text = if *content_type == ContentType::Files {
        join_file_paths(&split_file_paths(&text))
    } else {
        text.into_owned()
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");

    let char_count = text.chars().count();
    if char_count > max_len {
        if max_len <= 3 {
            return text.chars().take(max_len).collect();
        }
        let start_len = ((max_len - 3) * 2 / 3).max(1);
        let end_len = max_len - start_len - 3;
        format!(
            "{}...{}",
            text.chars().take(start_len).collect::<String>(),
            text.chars().skip(char_count - end_len).collect::<String>()
        )
    } else {
        text
    }
}

fn add_clip_menu_item(
    app: &AppHandle,
    item: &ClipPreviewItem,
    icon: Option<tauri::image::Image<'static>>,
    max_len: usize,
    i18n: &TrayI18n,
) -> Result<Box<dyn tauri::menu::IsMenuItem<tauri::Wry>>, tauri::Error> {
    let preview = match item
        .label
        .as_deref()
        .filter(|label| !label.trim().is_empty())
    {
        Some(label) => truncate_content(label.as_bytes(), &ContentType::Text, max_len, i18n),
        None => truncate_content(&item.preview_content, &item.content_type, max_len, i18n),
    };

    Ok(match icon {
        Some(icon) => Box::new(
            IconMenuItemBuilder::with_id(format!("clip:{}", item.id), preview)
                .icon(icon)
                .build(app)?,
        ),
        None => {
            Box::new(MenuItemBuilder::with_id(format!("clip:{}", item.id), preview).build(app)?)
        }
    })
}

pub fn build_tray_menu(
    app: &AppHandle,
) -> Result<tauri::menu::Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let state = app.state::<AppState>();

    let settings = state.settings.get();
    let max_pinned_in_tray = settings.max_pinned_in_tray;
    let max_recent_in_tray = if settings.hide_tray_recent {
        0
    } else {
        settings.max_recent_in_tray
    };
    let max_len = settings.tray_text_length;
    let i18n = TrayI18n::new(&settings.locale);

    let (pinned_items, labels, recent_items) = {
        let storage = state.query_reader.lock().unwrap();
        let _snapshot = storage.read_transaction()?;
        (
            if settings.tray_labels_only {
                Vec::new()
            } else {
                storage.get_pinned_clip_previews(max_pinned_in_tray as i64)?
            },
            if settings.tray_labels_only {
                storage.get_labeled_favorites(max_pinned_in_tray)?
            } else {
                Vec::new()
            },
            storage.get_recent_clip_previews(max_recent_in_tray)?,
        )
    };

    let mut menu_builder = MenuBuilder::new(app)
        .item(&MenuItemBuilder::with_id("open_quickbar", i18n.open_quickbar).build(app)?);
    #[cfg(any(target_os = "macos", windows))]
    if settings.pocket {
        let count = crate::pocket::recoverable();
        if count > 0 {
            let title = match (settings.locale.as_str(), count) {
                ("zh-CN", _) => format!("找回口袋里的 {count} 项"),
                (_, 1) => "Reopen Pocket (1 item)".into(),
                _ => format!("Reopen Pocket ({count} items)"),
            };
            menu_builder =
                menu_builder.item(&MenuItemBuilder::with_id("recover_pocket", title).build(app)?);
        }
    }
    if crate::updates::is_ready_to_restart(app) {
        menu_builder = menu_builder.item(
            &MenuItemBuilder::with_id("restart_to_update", i18n.restart_to_update).build(app)?,
        );
    } else if let Some(version) = crate::updates::pending_version(app) {
        menu_builder = menu_builder.item(
            &MenuItemBuilder::with_id(
                "install_update",
                format!("{} {version}", i18n.install_update),
            )
            .build(app)?,
        );
    }
    menu_builder = menu_builder.separator();

    if !labels.is_empty() {
        menu_builder = menu_builder.item(
            &MenuItemBuilder::with_id("pinned_header", i18n.pinned_header)
                .enabled(false)
                .build(app)?,
        );
        for (id, label) in labels {
            let text = truncate_content(label.as_bytes(), &ContentType::Text, max_len, &i18n);
            menu_builder = menu_builder
                .item(&MenuItemBuilder::with_id(format!("clip:{id}"), text).build(app)?);
        }
        menu_builder = menu_builder.separator();
    }
    for (header_id, header_text, items) in [
        ("pinned_header", i18n.pinned_header, &pinned_items),
        ("recent_header", i18n.recent_header, &recent_items),
    ] {
        if items.is_empty() {
            continue;
        }
        let header = MenuItemBuilder::with_id(header_id, header_text)
            .enabled(false)
            .build(app)?;
        menu_builder = menu_builder.item(&header);

        for item in items {
            let icon = state.icon_cache.for_item(item, &state.query_reader)?;
            let menu_item = add_clip_menu_item(app, item, icon, max_len, &i18n)?;
            menu_builder = menu_builder.item(&*menu_item);
        }

        menu_builder = menu_builder.separator();
    }

    let pause_label = if settings.capture_paused {
        i18n.resume_capture
    } else {
        i18n.pause_capture
    };
    let pause_capture_item = MenuItemBuilder::with_id("pause_capture", pause_label).build(app)?;

    menu_builder = menu_builder
        .item(&MenuItemBuilder::with_id("clear_non_pinned", i18n.clear).build(app)?)
        .item(&pause_capture_item)
        .item(&MenuItemBuilder::with_id("settings", i18n.settings).build(app)?)
        .item(&MenuItemBuilder::with_id("quit", i18n.quit).build(app)?);

    Ok(menu_builder.build()?)
}

pub fn handle_tray_menu_event(app: &AppHandle, event: MenuEvent) {
    let event_id = event.id().as_ref();
    log::debug!("Menu event: {}", event_id);

    match event_id {
        #[cfg(any(target_os = "macos", windows))]
        "recover_pocket" => crate::pocket::recover(app),
        "open_quickbar" | "clear_non_pinned" | "settings" | "install_update" => {
            let state = app.state::<AppState>();
            let tab = match event_id {
                "settings" => Some("general"),
                "install_update" => Some("about"),
                _ => None,
            };
            if tab.is_some() {
                state.sequence.cancel();
            }
            let shown = if event_id != "open_quickbar" {
                crate::window::show_quickbar_focused(
                    app,
                    &state.quickbar_foreground_window,
                    &state.quickbar_panel,
                    crate::window::QuickBarPanel::Recent,
                )
            } else {
                crate::window::show_quickbar(
                    app,
                    &state.quickbar_foreground_window,
                    &state.quickbar_panel,
                )
            };
            if let Err(e) = shown {
                log::error!("Failed to show QuickBar from tray: {}", e);
            } else if let Some(tab) = tab {
                if let Err(e) = app.emit_to(
                    crate::window::QUICKBAR_WINDOW_LABEL,
                    "settings-open-tab",
                    tab,
                ) {
                    log::error!("Failed to open settings: {e}");
                }
            } else if event_id == "clear_non_pinned" {
                if let Err(e) = app.emit_to(
                    crate::window::QUICKBAR_WINDOW_LABEL,
                    "confirm-clear-history",
                    (),
                ) {
                    log::error!("Failed to open the clear history dialog: {e}");
                }
            }
        }
        "quit" => {
            log::info!("Quit menu clicked");
            app.exit(0);
        }

        "restart_to_update" => app.restart(),
        "pause_capture" => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let state: tauri::State<AppState> = app.state();
                if let Err(error) = crate::settings_update::set_capture_paused(&app, &state, None) {
                    log::error!("Failed to change recording state: {error}");
                }
            });
        }

        id if id.starts_with("clip:") => {
            let clip_id = id.strip_prefix("clip:").unwrap().to_string();
            log::info!("Clip item clicked: {}", clip_id);
            let sequence = crate::paste::clipboard_sequence();

            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let preview = app_clone
                    .state::<AppState>()
                    .storage
                    .lock()
                    .unwrap()
                    .get_preview_by_id(&clip_id);
                let item = match preview {
                    Ok(Some(item)) => item,
                    Ok(None) => return,
                    Err(e) => {
                        log::error!("Read tray item: {e}");
                        return;
                    }
                };
                let remote = item.content_type == ContentType::Files
                    && item.source_device.is_some()
                    && !item.local_files;
                let result = async {
                    if remote {
                        let status =
                            crate::sync::get_remote_file_status(app_clone.clone(), clip_id.clone())
                                .await?;
                        if !status.ready {
                            crate::sync::fetch_remote_files(app_clone.clone(), clip_id.clone())
                                .await?;
                        }
                        return crate::paste::copy_download(&app_clone, clip_id.clone(), sequence)
                            .await;
                    }
                    crate::paste::copy_clip_to_clipboard_internal(
                        &app_clone,
                        &clip_id,
                        crate::paste::ClipAction::Single,
                        None,
                    )
                    .await
                    .map(|_| true)
                }
                .await;
                match result {
                    Ok(true) => notify_copied(&app_clone),
                    Ok(false) => {}
                    Err(error) if error == crate::photos::OUTPUT_ERROR => {
                        crate::photos::notify_output_error(&app_clone);
                    }
                    Err(error) if remote => {
                        if let Err(e) =
                            crate::commands::show_quickbar(app_clone.clone(), app_clone.state())
                                .await
                        {
                            log::error!("Open QuickBar for tray file: {e}");
                            return;
                        }
                        let item = crate::storage::FrontendClipItem::from_preview(item);
                        if let Err(e) = app_clone.emit_to(
                            crate::window::QUICKBAR_WINDOW_LABEL,
                            "remote-files-failed",
                            serde_json::json!({"item":item,"error":error}),
                        ) {
                            log::error!("Show tray file failure: {e}");
                        }
                    }
                    Err(_) => log::error!("Failed to copy the selected tray item"),
                }
            });
        }
        _ => {
            log::debug!("Unhandled menu event: {}", event_id);
        }
    }
}

pub fn handle_tray_icon_event(tray: &TrayIcon, event: TrayIconEvent) {
    let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    else {
        return;
    };
    let app = tray.app_handle();
    let state = app.state::<AppState>();
    if !state.settings.get().tray_click_opens_quickbar {
        return;
    }
    if let Err(e) = crate::window::toggle_quickbar_from_tray(
        app,
        &state.quickbar_foreground_window,
        &state.quickbar_panel,
    ) {
        log::error!("Failed to toggle QuickBar from tray: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
fn notify_copied(app: &AppHandle) {
    let chinese = app.state::<AppState>().settings.get().locale == "zh-CN";
    let body = if chinese {
        "内容已复制到剪贴板"
    } else {
        "Content copied to clipboard"
    };
    let _ = app
        .notification()
        .builder()
        .title(if chinese { "已复制" } else { "Copied" })
        .body(body)
        .show();
}

#[cfg(target_os = "linux")]
fn notify_copied(_app: &AppHandle) {}

pub fn update_indicator(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let state = app.state::<AppState>();
    let paused = state.settings.get().capture_paused;
    let progress = state.sequence.counts();
    let title = match progress {
        Some((n, total)) => format!("{n}/{total}"),
        None if paused => "Ⅱ".to_owned(),
        None => String::new(),
    };
    #[cfg(not(windows))]
    if let Err(e) = tray.set_title(Some(&title)) {
        log::warn!("Tray status failed: {e}");
    }
    #[cfg(not(target_os = "linux"))]
    if let Err(e) = tray.set_tooltip(Some(format!("ClipLeaf {title}"))) {
        log::warn!("Tray tooltip failed: {e}");
    }
    #[cfg(windows)]
    if let Some(original) = app.default_window_icon() {
        let width = original.width();
        let height = original.height();
        let mut pixels = original.rgba().to_vec();
        for y in 0..height {
            for x in 0..width {
                let bar = progress.is_some_and(|(n, total)| {
                    y * 6 >= height * 5 && (x as usize) * total < (width as usize) * n
                });
                let pause = paused && y * 2 >= height && (matches!(x * 8 / width, 4 | 6));
                if bar || pause {
                    let offset = ((y * width + x) * 4) as usize;
                    pixels[offset..offset + 4].copy_from_slice(&[255, 177, 40, 255]);
                }
            }
        }
        if let Err(e) = tray.set_icon(Some(tauri::image::Image::new_owned(pixels, width, height))) {
            log::warn!("Tray badge failed: {e}");
        }
    }
}

#[derive(Default)]
pub(crate) struct MenuRefresh {
    active: bool,
    pending: bool,
}

impl MenuRefresh {
    fn request(&mut self) -> bool {
        let start_worker = !self.active;
        self.active = true;
        self.pending = true;
        start_worker
    }

    fn begin(&mut self) {
        self.pending = false;
    }

    fn finish(&mut self) -> bool {
        self.active = self.pending;
        self.active
    }
}

pub fn update_tray_menu(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.menu_refresh.lock().unwrap().request() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            state.menu_refresh.lock().unwrap().begin();
            if let Err(error) = refresh_menu(&app, false, None) {
                log::error!("Failed to refresh tray menu: {error}");
            }
            if !state.menu_refresh.lock().unwrap().finish() {
                break;
            }
        }
    });
}

pub fn refresh_menu(
    app: &AppHandle,
    restrict_content: bool,
    changed_image: Option<&str>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.tray_menu_lock.lock().unwrap();
    if let Some(id) = changed_image {
        state.icon_cache.invalidate(id);
    }
    let tray = app.tray_by_id(TRAY_ID).ok_or("Tray unavailable")?;
    let result = build_tray_menu(app).and_then(|menu| Ok(tray.set_menu(Some(menu))?));
    if let Err(error) = result {
        if restrict_content {
            let labels = TrayI18n::new(&state.settings.get().locale);
            let safe_menu = MenuBuilder::new(app)
                .text("open_quickbar", labels.open_quickbar)
                .text("settings", labels.settings)
                .text("quit", labels.quit)
                .build();
            if let Err(e) = safe_menu.and_then(|menu| tray.set_menu(Some(menu))) {
                log::error!("Could not replace tray menu: {e}");
                tray.set_visible(false).map_err(|e| e.to_string())?;
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::ContentType;

    #[test]
    fn menu_requests_coalesce_before_and_during_a_refresh() {
        let mut refresh = MenuRefresh::default();
        assert!(refresh.request());
        assert!(!refresh.request());
        refresh.begin();
        assert!(!refresh.request());
        assert!(!refresh.request());
        assert!(refresh.finish());
        assert!(!refresh.request());
        refresh.begin();
        assert!(!refresh.finish());
        assert!(refresh.request());
        refresh.begin();
        assert!(!refresh.finish());
    }

    #[test]
    fn annotation_changes_replace_only_the_affected_icon() {
        let cache = TrayIconCache::new();
        let original = crate::qr::tests::qr_png("original", false);
        let masked = crate::clipboard::encode_png(&image::DynamicImage::new_rgba8(2, 2)).unwrap();
        let before = cache.create("image", &original).unwrap();
        cache.create("other", &original).unwrap();
        cache.invalidate("image");
        let after = cache.create("image", &masked).unwrap();
        assert_ne!(before.rgba(), after.rgba());
        assert!(cache.cache.lock().unwrap().contains("other"));
        cache.invalidate("image");
        assert_eq!(
            cache.create("image", &original).unwrap().rgba(),
            before.rgba()
        );
    }

    #[test]
    fn test_truncate_content_text() {
        let i18n = TrayI18n::new("en");
        let content = b"Line 1\nLine 2\r\nLine 3";
        let result = truncate_content(content, &ContentType::Text, 50, &i18n);
        assert_eq!(result, "Line 1 Line 2 Line 3");
    }

    #[test]
    fn test_truncate_content_tiny_limits_do_not_underflow() {
        let i18n = TrayI18n::new("en");
        let content = b"abcdefg";

        let tiny = truncate_content(content, &ContentType::Text, 3, &i18n);
        let compact = truncate_content(content, &ContentType::Text, 6, &i18n);

        assert_eq!("abc", tiny);
        assert_eq!("ab...g", compact);
    }

    #[test]
    fn test_truncate_content_files_renders_path_text() {
        let i18n = TrayI18n::new("en");
        let content = crate::storage::encode_file_paths(&[
            "/Users/alice/a\nfile.txt".into(),
            "/Users/alice/b.png".into(),
        ]);
        let result = truncate_content(content.as_bytes(), &ContentType::Files, 100, &i18n);

        assert_eq!("/Users/alice/a file.txt /Users/alice/b.png", result);
    }
}
