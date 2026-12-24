#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    use crate::{window, AppState};

    static REQUEST: AtomicU64 = AtomicU64::new(0);
    const WATCH_LIMIT: Duration = Duration::from_secs(180);
    const WATCH_INTERVAL: Duration = Duration::from_millis(500);

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
        static kAXTrustedCheckOptionPrompt: *const std::ffi::c_void;
    }

    pub fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn open_settings(app: &AppHandle) -> Result<(), String> {
        use tauri_plugin_opener::OpenerExt;

        app.opener()
            .open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                None::<&str>,
            )
            .map_err(|e| format!("Failed to open Accessibility settings: {e}"))
    }

    pub fn request_access(app: &AppHandle) -> Result<(), String> {
        use objc2::rc::Retained;
        use objc2_foundation::{NSDictionary, NSNumber, NSString};

        let key = unsafe { &*kAXTrustedCheckOptionPrompt.cast::<NSString>() };
        let prompt = NSNumber::new_bool(false);
        let options = NSDictionary::from_slices(&[key], &[&*prompt]);
        let trusted = unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) };
        if !trusted {
            open_settings(app)?;
        }
        let handle = app.clone();
        window::run_action_on_main_thread(app, "request_access", move || {
            if trusted {
                REQUEST.fetch_add(1, Ordering::SeqCst);
                return finish(&handle, true);
            }
            window::show_accessibility_guide(&handle)?;
            let request = REQUEST.fetch_add(1, Ordering::SeqCst) + 1;
            tauri::async_runtime::spawn(watch(handle, request));
            Ok(())
        })
    }

    async fn watch(app: AppHandle, request: u64) {
        let active = move |app: &AppHandle| {
            REQUEST.load(Ordering::SeqCst) == request
                && app
                    .get_webview_window(window::ACCESSIBILITY_WINDOW_LABEL)
                    .is_some()
        };
        let deadline = Instant::now() + WATCH_LIMIT;
        let granted = loop {
            tokio::time::sleep(WATCH_INTERVAL).await;
            if !active(&app) {
                return;
            }
            if Instant::now() >= deadline {
                break false;
            }
            if is_trusted() {
                break true;
            }
        };
        let handle = app.clone();
        let dispatch = app.run_on_main_thread(move || {
            if !active(&handle) {
                return;
            }
            if let Err(error) = finish(&handle, granted) {
                log::error!("Failed to finish Accessibility guidance: {error}");
            }
        });
        if let Err(error) = dispatch {
            log::error!("Failed to schedule Accessibility return: {error}");
        }
    }

    fn finish(app: &AppHandle, granted: bool) -> Result<(), String> {
        if let Some(guide) = app.get_webview_window(window::ACCESSIBILITY_WINDOW_LABEL) {
            guide.destroy().map_err(|e| e.to_string())?;
        }
        if !granted {
            return Ok(());
        }
        let state = app.state::<AppState>();
        window::show_quickbar(
            app,
            &state.quickbar_foreground_window,
            &state.quickbar_panel,
        )?;
        app.emit("accessibility-permission-granted", ())
            .map_err(|e| e.to_string())
    }

    static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

    pub fn guide_reauthorization(app: &AppHandle) {
        if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
            return;
        }

        let zh = app
            .state::<AppState>()
            .settings
            .get()
            .locale
            .starts_with("zh");

        let (title, body, open_btn, later_btn) = if zh {
            (
                "需要辅助功能权限",
                "内容已复制，可以手动粘贴。要自动粘贴，请在系统设置的“辅助功能”列表里打开 ClipLeaf。\
                 \n\n已经打开还是不行？先移除 ClipLeaf，再重新添加。",
                "打开系统设置",
                "稍后",
            )
        } else {
            (
                "Accessibility permission needed",
                "The content has been copied. You can paste it manually. To enable auto-paste, \
                 turn on ClipLeaf in the Accessibility list in System Settings.\n\n\
                 Already on but still not working? Remove ClipLeaf and add it again.",
                "Open System Settings",
                "Later",
            )
        };

        let app_for_main = app.clone();
        let app_for_settings = app.clone();
        let dispatch = app.run_on_main_thread(move || {
            app_for_main
                .dialog()
                .message(body)
                .title(title)
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    open_btn.to_string(),
                    later_btn.to_string(),
                ))
                .show(move |open_pressed| {
                    DIALOG_OPEN.store(false, Ordering::SeqCst);
                    if open_pressed {
                        if let Err(e) = request_access(&app_for_settings) {
                            log::error!("{e}");
                        }
                    }
                });
        });

        if let Err(e) = dispatch {
            DIALOG_OPEN.store(false, Ordering::SeqCst);
            log::error!("Failed to show accessibility dialog: {e}");
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{guide_reauthorization, is_trusted, request_access};

#[cfg(not(target_os = "macos"))]
pub fn is_trusted() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub fn request_access(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}
