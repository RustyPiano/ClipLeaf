#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accessibility;
mod autostart;
mod clipboard;
mod commands;
mod diagnostics;
mod drag_out;
mod file_preview;
mod identity;
mod links;
mod migration;
mod output;
mod paste;
mod phone;
mod photos;
#[cfg(any(target_os = "macos", windows))]
mod pocket;
mod preview;
mod qr;
mod remote_config;
mod search;
mod secrets;
mod sequence;
mod settings;
mod settings_update;
mod shortcuts;
mod storage;
mod sync;
mod tray;
mod updates;
mod usage;
mod window;

use commands::{
    batch_delete_clips, batch_toggle_pin, check_accessibility_permission,
    check_clipboard_permission, check_for_updates, clear_non_pinned_history, complete_onboarding,
    copy_plain_text, copy_to_system_clipboard, count_expired_clips, create_pinned_clip,
    decode_qr_code, delete_clip, delete_old_backups, disable_global_shortcut,
    enable_global_shortcut, export_favorites, get_app_icon, get_clip, get_current_data_path,
    get_diagnostics, get_image_qr, get_image_text, get_pinned_clips, get_recent_clips,
    get_settings, get_storage_usage, get_update_status, hide_quickbar, import_favorites,
    install_update, list_old_backups, migrate_data_location, move_pinned,
    open_accessibility_settings, open_folder, open_licenses, open_log_folder, open_url, paste_clip,
    paste_clips, reorder_pinned, restart_app, reveal_in_folder, search_clips, set_clip_label,
    set_quickbar_panel, show_quickbar, toggle_pin, undo_delete_clip, update_clip_content,
    update_settings,
};
use paste::CopyWrite;
use settings::SettingsManager;
use storage::{clip_images, ClipStorage};
use tray::{build_tray_menu, TrayIconCache, TRAY_ID};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;

struct RecoveringStorage;

pub struct AppState {
    pub(crate) sync: sync::Service,
    pub(crate) capture_generation: std::sync::atomic::AtomicU64,
    pub(crate) file_output: Mutex<Arc<photos::FileOutput>>,
    pub(crate) capture_failed: std::sync::atomic::AtomicBool,
    pub storage: Arc<Mutex<ClipStorage>>,
    pub(crate) ecopaste_import: Mutex<Option<Arc<std::sync::atomic::AtomicBool>>>,
    pub(crate) query_reader: Arc<Mutex<ClipStorage>>,
    pub clipboard_use_lock: tokio::sync::Mutex<()>,
    pub settings: Arc<SettingsManager>,
    pub settings_write_lock: Mutex<()>,
    pub tray_menu_lock: Mutex<()>,
    pub(crate) menu_refresh: Mutex<tray::MenuRefresh>,
    pub(crate) last_copied_by_us: Arc<Mutex<Option<CopyWrite>>>,
    pub(crate) sequence: sequence::PasteSequence,
    pub icon_cache: Arc<TrayIconCache>,
    pub quickbar_foreground_window: window::ForegroundWindowStore,
    pub quickbar_panel: window::QuickBarPanelStore,
    pub link_rules: Mutex<Arc<links::LinkRules>>,
    remote_config: Mutex<remote_config::RemoteConfig>,
}

fn initialize_storage_core(
    default_dir: &Path,
    custom_data_path: Option<String>,
    mut on_database_reset: impl FnMut(&Path),
) -> Result<ClipStorage, String> {
    if let Some(path) = &custom_data_path {
        if !identity::has_history_database(Path::new(path)) {
            return Err(format!("Clipboard database unavailable: {path}"));
        }
    }
    let dir = custom_data_path
        .map(PathBuf::from)
        .unwrap_or_else(|| default_dir.to_path_buf());
    log::info!("Using data directory: {:?}", dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create data directory {}: {}", dir.display(), e))?;

    identity::rename_legacy_database(&dir)?;
    let db_path = dir.join(identity::DATABASE_FILE);
    log::info!("Database path: {:?}", db_path);
    let open_error =
        |e: rusqlite::Error| format!("Failed to open database at {}: {}", db_path.display(), e);

    match ClipStorage::new(&db_path) {
        Ok(storage) => Ok(storage),
        Err(e) if !storage::is_corrupt_database_error(&e) => Err(open_error(e)),
        Err(e) => {
            let open_err = open_error(e);
            log::warn!(
                "SQLite reported a corrupt database; resetting: {}",
                open_err
            );

            if let Some(backup_path) =
                storage::quarantine_corrupt_database(&db_path).map_err(|e| {
                    format!(
                        "Failed to quarantine corrupt database at {}: {}; original error: {}",
                        db_path.display(),
                        e,
                        open_err
                    )
                })?
            {
                on_database_reset(&backup_path);
            }

            ClipStorage::new(&db_path).map_err(open_error)
        }
    }
}

fn resolve_storage(
    app: &tauri::AppHandle,
    custom_data_path: Option<String>,
) -> Result<(ClipStorage, ClipStorage), String> {
    let default_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve the application data directory: {}", e))?;

    let mut storage = initialize_storage_core(&default_dir, custom_data_path, |backup_path| {
        notify_issue(
            app,
            "历史记录已重置 / History reset",
            &format!(
                "剪贴板历史数据库已损坏，已重置为新的空数据库。旧文件已保留在：\n{}\n\n\
                 The clipboard history database was corrupted and has been reset. \
                 The old file was kept at:\n{}",
                backup_path.display(),
                backup_path.display()
            ),
        );
    })?;
    storage
        .verify_sync_identity(&app.config().identifier)
        .map_err(|e| e.to_string())?;
    storage.clean_received().map_err(|e| e.to_string())?;
    storage.attach_outputs(app.path().app_cache_dir().map_err(|e| e.to_string())?)?;
    let query_reader = storage.open_query_reader().map_err(|e| e.to_string())?;
    let reader = storage.open_output_reader().map_err(|e| e.to_string())?;
    app.manage(clip_images::ImageReader::from(reader));
    Ok((storage, query_reader))
}

fn notify_issue(app: &tauri::AppHandle, title: &str, message: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    let app_for_dialog = app.clone();
    let title = title.to_string();
    let message = message.to_string();
    let dispatch = app.run_on_main_thread(move || {
        app_for_dialog
            .dialog()
            .message(message)
            .title(title)
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::Ok)
            .show(|_| {});
    });

    if let Err(e) = dispatch {
        log::error!("Failed to show alert dialog: {}", e);
    }
}

fn select_existing_storage(app: &tauri::AppHandle, manager: Arc<SettingsManager>, error: String) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let app = app.clone();
    std::thread::spawn(move || {
        let mut settings = manager.get();
        let zh = settings.locale == "zh-CN";
        let (title, choose, quit, prompt, invalid) = if zh {
            (
                "无法访问剪贴板数据",
                "选择数据目录",
                "退出",
                "请重新连接磁盘，或选择已有的 ClipLeaf 数据目录。",
                "未找到可用的 clipleaf.db。请选择已有的 ClipLeaf 数据目录。",
            )
        } else {
            (
                "Clipboard data unavailable",
                "Choose folder",
                "Quit",
                "Reconnect the drive or select an existing ClipLeaf data folder.",
                "Could not open clipleaf.db. Choose an existing ClipLeaf data folder.",
            )
        };
        let mut message = format!("{prompt}\n\n{error}");
        while app
            .dialog()
            .message(&message)
            .title(title)
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                choose.into(),
                quit.into(),
            ))
            .blocking_show()
        {
            #[cfg(target_os = "macos")]
            if let Err(error) = window::activate_for_dialog(&app) {
                message = error;
                continue;
            }
            let Some(folder) = app
                .dialog()
                .file()
                .set_can_create_directories(false)
                .blocking_pick_folder()
            else {
                break;
            };
            let path = folder.into_path();
            let Ok(path) = path else {
                message = invalid.into();
                continue;
            };
            let Some(dir) = path.to_str() else {
                message = invalid.into();
                continue;
            };
            if !valid_storage_folder(&path) {
                message = invalid.into();
                continue;
            }
            settings.custom_data_path = Some(dir.to_string());
            match manager.save(&app, &settings) {
                Ok(()) => app.restart(),
                Err(error) => message = error,
            }
        }
        std::process::exit(1);
    });
}

fn valid_storage_folder(folder: &Path) -> bool {
    ClipStorage::validate_existing(&folder.join(identity::DATABASE_FILE)).is_ok()
}

fn spawn_fatal_alert(app: &tauri::AppHandle, message: String) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    let app = app.clone();
    std::thread::spawn(move || {
        app.dialog()
            .message(message)
            .title("ClipLeaf 无法启动 / ClipLeaf cannot start")
            .kind(MessageDialogKind::Error)
            .buttons(MessageDialogButtons::Ok)
            .blocking_show();
        std::process::exit(1);
    });
}

fn main() {
    diagnostics::install_panic_hook();

    #[cfg(target_os = "linux")]
    if !matches!(
        std::env::var("XDG_SESSION_TYPE").as_deref(),
        Ok("x11" | "wayland")
    ) {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        std::env::set_var("XDG_SESSION_TYPE", if wayland { "wayland" } else { "x11" });
    }

    #[cfg(target_os = "macos")]
    match identity::relaunch_from_renamed_bundle() {
        Ok(true) => return,
        Ok(false) => {}
        Err(e) => log::error!("Failed to rename the app bundle to ClipLeaf.app: {e}"),
    }

    let context = tauri::generate_context!();
    #[cfg(target_os = "macos")]
    let context = {
        let mut context = context;
        for config in &mut context.config_mut().app.windows {
            if config.label == window::QUICKBAR_WINDOW_LABEL {
                config.focus = false;
            }
        }
        context
    };
    let identity_migration = identity::migrate_legacy_identity(&context.config().identifier);

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    #[cfg(windows)]
    let builder = builder.device_event_filter(tauri::DeviceEventFilter::Always);
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            let app_for_main = app.clone();
            if let Err(e) = app.run_on_main_thread(move || window::reopen_quickbar(&app_for_main)) {
                log::error!("Failed to schedule QuickBar for second-instance launch: {e}");
            }
        }))
        .register_asynchronous_uri_scheme_protocol("clip", |context, request, responder| {
            let app = context.app_handle().clone();
            let label = context.webview_label().to_owned();
            tauri::async_runtime::spawn_blocking(move || {
                let reader = app.try_state::<clip_images::ImageReader>();
                responder.respond(clip_images::serve(reader.as_deref(), &label, &request));
            });
        })
        .plugin(diagnostics::log_plugin())
        .manage(updates::UpdateState::default())
        .manage(phone::Service::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            log::info!("ClipLeaf {} starting", app.package_info().version);
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let identity_migrated = match identity_migration {
                Ok(migrated) => migrated,
                Err(fatal_error) => {
                    log::error!("ClipLeaf cannot migrate ClipMan data: {fatal_error}");
                    for (label, window) in app.webview_windows() {
                        if let Err(e) = window.destroy() {
                            log::warn!(
                                "Failed to destroy window '{label}' during fatal startup: {e}"
                            );
                        }
                    }
                    spawn_fatal_alert(
                        app.handle(),
                        format!(
                            "ClipLeaf 无法迁移 ClipMan 的数据，应用即将退出。原数据未被删除。\n\
                             ClipLeaf could not migrate the ClipMan data and will exit. The original data was not deleted.\n\n{fatal_error}"
                        ),
                    );
                    return Ok(());
                }
            };

            let settings_manager = Arc::new(SettingsManager::default());
            if let Err(e) = settings_manager.load(app.handle()) {
                log::error!("Failed to load settings; capture paused: {e}");
                notify_issue(
                    app.handle(),
                    "设置读取失败 / Settings could not be loaded",
                    "已暂停剪贴板记录，原设置文件仍然保留。请检查设置文件后重启，或在设置中确认隐私选项，保存后从托盘恢复记录。可在“关于”中打开错误日志。\n\n\
                     Clipboard recording is paused. Your original settings file is intact. Check the file and restart, or review and save your privacy settings before resuming recording from the tray. Open About to view the error log.",
                );
            }

            let settings = settings_manager.get();
            let (storage, query_reader) = match resolve_storage(app.handle(), settings.custom_data_path.clone()) {
                Ok(storage) => storage,
                Err(fatal_error) => {
                    log::error!("ClipLeaf cannot start: {}", fatal_error);
                    for (label, window) in app.webview_windows() {
                        if let Err(e) = window.destroy() {
                            log::warn!(
                                "Failed to destroy window '{label}' during fatal startup: {e}"
                            );
                        }
                    }
                    if settings.custom_data_path.is_some() {
                        app.manage(RecoveringStorage);
                        select_existing_storage(app.handle(), settings_manager, fatal_error);
                        return Ok(());
                    }
                    spawn_fatal_alert(
                        app.handle(),
                        format!(
                            "ClipLeaf 无法初始化数据存储，应用即将退出。\n\
                             ClipLeaf could not initialize its data storage and will exit.\n\n{fatal_error}"
                        ),
                    );
                    return Ok(());
                }
            };

            let last_copied_by_us = Arc::new(Mutex::new(None));
            let quickbar_foreground_window = Arc::new(Mutex::new(None));
            let quickbar_panel = Arc::new(Mutex::new(window::QuickBarPanel::Recent));

            app.manage(AppState {
                sync:sync::Service::default(),
                capture_generation: Default::default(),
                file_output: Mutex::new(Arc::new(photos::FileOutput::new(app.path().app_cache_dir()?))),
                capture_failed: Default::default(),
                storage: Arc::new(Mutex::new(storage)),
                ecopaste_import: Default::default(),
                query_reader: Arc::new(Mutex::new(query_reader)),
                clipboard_use_lock: tokio::sync::Mutex::new(()),
                settings: settings_manager.clone(),
                settings_write_lock: Mutex::new(()),
                tray_menu_lock: Mutex::new(()),
                menu_refresh: Mutex::default(),
                last_copied_by_us: last_copied_by_us.clone(),
                sequence: sequence::PasteSequence::default(),
                icon_cache: Arc::new(TrayIconCache::new()),
                quickbar_foreground_window: quickbar_foreground_window.clone(),
                quickbar_panel: quickbar_panel.clone(),
                link_rules: Mutex::new(Arc::new(links::load(app.handle()))),
                remote_config: Mutex::new(remote_config::load(app.handle())),
            });

            if let Err(e) = usage::start(app.handle()) {
                log::warn!("Could not start usage statistics: {e}");
            }

            if let Err(e) = window::setup_windows(app.handle()) {
                log::error!("Failed to set up QuickBar windows: {}", e);
            }

            if settings.enable_autostart {
                if let Err(e) = autostart::initialize_autostart(app.handle(), identity_migrated) {
                    log::error!("Failed to initialize autostart: {e}");
                }
            }

            let menu = build_tray_menu(app.handle())?;

            #[cfg(target_os = "macos")]
            let tray_builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(
                tauri::image::Image::new(include_bytes!("../icons/tray-icon.rgba"), 36, 36),
            );
            #[cfg(not(target_os = "macos"))]
            let tray_builder =
                TrayIconBuilder::with_id(TRAY_ID).icon(app.default_window_icon().unwrap().clone());

            let _tray = tray_builder
                .menu(&menu)
                .show_menu_on_left_click(!settings.tray_click_opens_quickbar)
                .on_menu_event(tray::handle_tray_menu_event)
                .on_tray_icon_event(tray::handle_tray_icon_event)
                .build(app)?;

            tray::update_indicator(app.handle());
            log::info!("System tray initialized");

            storage::image_queue::start(app.handle())?;

            if let Err(e) = clipboard::start_monitor(app.handle().clone(), last_copied_by_us) {
                log::error!("ClipLeaf cannot start: {e}");
                spawn_fatal_alert(
                    app.handle(),
                    format!(
                        "ClipLeaf 无法启动剪贴板监听，应用即将退出。\n\
                         ClipLeaf could not start clipboard monitoring and will exit.\n\n{e}"
                    ),
                );
                return Ok(());
            }
            log::info!("Clipboard monitoring started");
            #[cfg(any(target_os = "macos", windows))]
            pocket::start(app.handle())?;

            if let Err(e) = shortcuts::enable_shortcuts(
                app.handle(), settings, quickbar_foreground_window, quickbar_panel,
            ) {
                log::error!("{e}");
            }

            if !shortcuts::shortcut_failures_for(app.handle()).is_empty() {
                use tauri::Emitter;
                let _ = app.emit("shortcut-failed", ());
            }

            let state=app.state::<AppState>();
            state.sync.resume(app.handle(),&state.storage);
            settings_update::start_history_expiry(app.handle().clone());
            updates::spawn_periodic_checks(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            phone::get_phone_status,
            phone::start_phone_link,
            phone::cancel_phone_link,
            phone::disconnect_phone,
            phone::send_to_phone,
            sync::get_sync_status,
            sync::get_remote_file_status,
            sync::fetch_remote_files,
            sync::cancel_remote_files,
            sync::start_pairing,
            sync::cancel_pairing,
            sync::join_with_code,
            sync::set_sync_choices,
            sync::rename_sync_device,
            sync::remove_sync_device,
            sync::leave_sync_group,
            commands::exclude_source,
            commands::set_capture_paused,
            clipboard::pick_ignored_app,
            clipboard::copy_example,
            shortcuts::shortcut_failures,
            get_recent_clips,
            commands::get_copy_history,
            get_pinned_clips,
            get_app_icon,
            commands::recent_source_apps,
            get_clip,
            get_image_text,
            get_image_qr,
            commands::get_annotation,
            commands::save_annotation,
            commands::remove_annotation,
            search_clips,
            commands::get_preview_highlights,
            toggle_pin,
            batch_toggle_pin,
            delete_clip,
            undo_delete_clip,
            batch_delete_clips,
            get_settings,
            update_settings,
            usage::record_usage,
            check_clipboard_permission,
            check_accessibility_permission,
            open_accessibility_settings,
            #[cfg(target_os = "macos")]
            pocket::macos::set_pocket_theme,
            #[cfg(windows)]
            pocket::windows::pocket_state,
            #[cfg(windows)]
            pocket::windows::pocket_layout,
            #[cfg(windows)]
            pocket::windows::pocket_picture,
            #[cfg(windows)]
            pocket::windows::pocket_action,
            #[cfg(target_os = "macos")]
            drag_out::accessibility_guide_info,
            #[cfg(target_os = "macos")]
            drag_out::drag_application,
            clear_non_pinned_history,
            commands::read_clipboard_text,
            copy_plain_text,
            copy_to_system_clipboard,
            decode_qr_code,
            output::save_clip_file,
            drag_out::drag_clips,
            output::use_clip_file,
            output::begin_image,
            output::prepare_image,
            output::prepare_stitch,
            output::finish_compression,
            output::discard_image,
            output::use_image_result,
            commands::preview_clip_text,
            commands::preview_table_cells,
            commands::get_clip_html,
            sequence::start_fragment_sequence,
            commands::use_draft,
            sequence::start_paste_sequence,
            sequence::resume_paste_sequence,
            sequence::get_paste_progress,
            window::sequence_pointer_inside,
            window::set_window_held,
            window::set_quickbar_keep_open,
            window::placement::start_quickbar_drag,
            window::placement::reset_quickbar_position,
            window::quickbar_target_name,
            window::request_quickbar_focus,
            window::set_quickbar_search_focus,
            paste_clip,
            paste_clips,
            set_clip_label,
            commands::undo_clip_label,
            update_clip_content,
            create_pinned_clip,
            move_pinned,
            reorder_pinned,
            hide_quickbar,
            show_quickbar,
            set_quickbar_panel,
            check_for_updates,
            get_update_status,
            install_update,
            restart_app,
            complete_onboarding,
            get_storage_usage,
            commands::image_cleanup_options,
            commands::clean_images,
            storage::image_cleanup::image_cleanup_previews,
            phone::cancel_phone_send,
            preview::save_plain_copy,
            file_preview::file_info,
            preview::start_file_sequence,
            preview::undo_text_edit,
            commands::choose_settings_path,
            photos::set_without_location,
            commands::use_file_selection,
            count_expired_clips,
            list_old_backups,
            delete_old_backups,
            export_favorites,
            import_favorites,
            storage::ecopaste::find_ecopaste,
            storage::ecopaste::import_ecopaste,
            storage::ecopaste::stop_ecopaste_import,
            get_diagnostics,
            commands::open_feedback_email,
            open_licenses,
            open_log_folder,
            disable_global_shortcut,
            enable_global_shortcut,
            open_folder,
            commands::open_clip_url,
            open_url,
            reveal_in_folder,
            migrate_data_location,
            get_current_data_path
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                window::reopen_quickbar(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                #[cfg(any(target_os = "macos", windows))]
                pocket::stop(app);
                app.state::<phone::Service>().shutdown();
                if let Some(state) = app.try_state::<AppState>() {
                    state.sync.shutdown();
                }
            }
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
                if code.is_none() && app.try_state::<RecoveringStorage>().is_some() {
                    api.prevent_exit();
                } else if let Some(bar) = app.get_webview_window(window::QUICKBAR_WINDOW_LABEL) {
                    window::placement::remember_drag(&bar);
                }
            }
        });
}

#[cfg(test)]
mod storage_init_tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    fn temp_root(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("clipleaf_main_init_{}_{}", name, Uuid::new_v4()))
    }

    #[test]
    fn unusable_custom_dir_is_fatal() {
        let root = temp_root("custom_unusable");
        let default_dir = root.join("default");
        fs::create_dir_all(&default_dir).unwrap();

        let blocker_file = root.join("not_a_dir");
        fs::write(&blocker_file, b"x").unwrap();
        let bad_custom_dir = blocker_file.join("subdir");

        let result = initialize_storage_core(
            &default_dir,
            Some(bad_custom_dir.to_string_lossy().into_owned()),
            |_backup| panic!("should not need a database reset in this scenario"),
        );

        assert!(result.is_err());
        assert!(!default_dir.join("clipleaf.db").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_custom_drive_never_creates_an_empty_database() {
        let root = temp_root("offline");
        let drive = root.join("missing");
        assert!(initialize_storage_core(
            &root,
            Some(drive.to_string_lossy().into_owned()),
            |_| panic!()
        )
        .is_err());
        assert!(!drive.exists());
        assert!(!valid_storage_folder(&drive));
        fs::create_dir_all(&drive).unwrap();
        let path = drive.join(identity::DATABASE_FILE);
        fs::write(&path, b"unrelated").unwrap();
        assert!(!valid_storage_folder(&drive));
        fs::remove_file(&path).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE clips(id,content_type,content,content_hash,timestamp);")
            .unwrap();
        assert!(!valid_storage_folder(&drive));
        db.execute_batch("DROP TABLE clips; CREATE TABLE clips(id,content_type,content,timestamp,is_pinned,pin_order);").unwrap();
        assert!(valid_storage_folder(&drive));
        db.pragma_update(
            None,
            "user_version",
            crate::migration::CURRENT_DB_USER_VERSION + 1,
        )
        .unwrap();
        assert!(!valid_storage_folder(&drive));
        drop(db);
        fs::remove_file(&path).unwrap();
        drop(ClipStorage::new(&path).unwrap());
        assert!(valid_storage_folder(&drive));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrupt_database_is_quarantined_and_rebuilt() {
        let root = temp_root("corrupt_db");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("clipleaf.db"), b"not a sqlite database").unwrap();
        let folder = uuid::Uuid::new_v4().to_string();
        for suffix in ["", ".part"] {
            let path = root.join("received").join(format!("{folder}{suffix}"));
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("data"), b"file").unwrap();
        }

        let mut reset_backup_path = None;
        let result = initialize_storage_core(&root, None, |backup_path| {
            reset_backup_path = Some(backup_path.to_path_buf())
        });

        let storage = result.expect("should recover with a freshly rebuilt database");
        assert!(storage.get_recent_clip_previews(10).is_ok());

        let backup_path =
            reset_backup_path.expect("expected the corrupt-db reset notification to fire");
        assert!(backup_path.exists());
        assert!(backup_path.to_string_lossy().contains(".corrupt-"));
        assert_eq!(fs::read(&backup_path).unwrap(), b"not a sqlite database");
        storage.clean_received().unwrap();
        let name = format!(
            "{}.received",
            backup_path.file_name().unwrap().to_str().unwrap()
        );
        let isolated = root.join(&name);
        assert_eq!(
            fs::read(isolated.join(&folder).join("data")).unwrap(),
            b"file"
        );
        let backups = storage.old_backups().unwrap();
        assert_eq!(backups.iter().find(|b| b.name == name).unwrap().bytes, 8);
        assert_eq!(storage.delete_old_backups().unwrap(), backups.len());
        assert!(!isolated.exists());
        assert!(!backup_path.exists());

        drop(storage);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn non_corruption_open_failure_preserves_database_path() {
        let root = temp_root("non_corrupt_open_failure");
        let db_path = root.join("clipleaf.db");
        fs::create_dir_all(&db_path).unwrap();

        let result = initialize_storage_core(&root, None, |_backup| {
            panic!("non-corruption failures must not reset the database")
        });

        assert!(result.is_err());
        assert!(db_path.is_dir(), "the original path must remain untouched");
        let _ = fs::remove_dir_all(&root);
    }
}
