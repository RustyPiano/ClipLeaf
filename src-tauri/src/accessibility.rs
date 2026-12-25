#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PermissionPane {
    Accessibility,
    DeviceControl,
    ProtectionOverride,
}

#[cfg(any(target_os = "macos", test))]
fn pane_for(major: isize, minor: isize) -> PermissionPane {
    match (major, minor) {
        (..=26, _) => PermissionPane::Accessibility,
        (27, ..=2) => PermissionPane::DeviceControl,
        _ => PermissionPane::ProtectionOverride,
    }
}

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasteRoute {
    System,
    Target,
    Denied,
}

#[cfg(any(target_os = "macos", test))]
fn route_for(
    trusted: bool,
    all: Option<bool>,
    target_allowed: impl FnOnce() -> bool,
) -> PasteRoute {
    if all.unwrap_or(trusted) {
        PasteRoute::System
    } else if trusted && target_allowed() {
        PasteRoute::Target
    } else {
        PasteRoute::Denied
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::{NSDictionary, NSNumber, NSProcessInfo, NSString};

    use super::{pane_for, route_for, PasteRoute, PermissionPane};
    use crate::AppState;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
        static kAXTrustedCheckOptionPrompt: *const std::ffi::c_void;
    }

    pub fn is_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn pane() -> PermissionPane {
        let version = NSProcessInfo::processInfo().operatingSystemVersion();
        pane_for(version.majorVersion, version.minorVersion)
    }

    fn string_constant(name: &std::ffi::CStr) -> Option<&'static NSString> {
        unsafe {
            let symbol = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
            let value = *symbol.cast::<*const NSString>().as_ref()?;
            value.as_ref()
        }
    }

    fn target_options() -> Option<(&'static NSString, &'static NSString)> {
        Some((
            string_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier")?,
            string_constant(c"kAXTrustedCheckTargetAllApplications")?,
        ))
    }

    fn check(target: Option<(&NSString, &NSString)>, prompt: bool) -> bool {
        let key = unsafe { &*kAXTrustedCheckOptionPrompt.cast::<NSString>() };
        let prompt = NSNumber::new_bool(prompt);
        let options = match target {
            Some((target_key, identifier)) => NSDictionary::<NSString, AnyObject>::from_slices(
                &[key, target_key],
                &[&prompt, identifier],
            ),
            None => NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&prompt]),
        };
        unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) }
    }

    pub fn paste_route(foreground: Option<isize>) -> PasteRoute {
        let options = target_options();
        let all = options.map(|target| check(Some(target), false));
        route_for(is_trusted(), all, || {
            let Some((key, _)) = options else {
                return false;
            };
            foreground
                .and_then(|pid| {
                    NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
                })
                .and_then(|app| app.bundleIdentifier())
                .is_some_and(|id| !id.is_empty() && check(Some((key, &id)), false))
        })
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
        let target = target_options();
        if is_trusted() && target.is_none_or(|options| check(Some(options), false)) {
            return Ok(());
        }
        check(target, true);
        open_settings(app)
    }

    static WATCHING_FOR_ONBOARDING: AtomicBool = AtomicBool::new(false);
    const ONBOARDING_WATCH_LIMIT: std::time::Duration = std::time::Duration::from_secs(180);
    const ONBOARDING_WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

    pub fn show_onboarding_when_trusted(app: &AppHandle) {
        if is_trusted() || WATCHING_FOR_ONBOARDING.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + ONBOARDING_WATCH_LIMIT;
            while std::time::Instant::now() < deadline && !is_trusted() {
                std::thread::sleep(ONBOARDING_WATCH_INTERVAL);
            }
            WATCHING_FOR_ONBOARDING.store(false, Ordering::SeqCst);
            if !is_trusted() || app.state::<AppState>().settings.get().onboarding_completed {
                return;
            }
            let app_for_main = app.clone();
            let dispatch = app.run_on_main_thread(move || {
                let state = app_for_main.state::<AppState>();
                if let Err(e) = crate::window::show_quickbar(
                    &app_for_main,
                    &state.quickbar_foreground_window,
                    &state.quickbar_panel,
                ) {
                    log::error!("Failed to reopen onboarding after Accessibility was granted: {e}");
                }
            });
            if let Err(e) = dispatch {
                log::error!("Failed to schedule onboarding after Accessibility was granted: {e}");
            }
        });
    }

    static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

    pub fn guide_reauthorization(app: &AppHandle) {
        if let Err(error) = app.emit("accessibility-permission-required", ()) {
            log::error!("Failed to report missing paste permission: {error}");
        }
        if DIALOG_OPEN.swap(true, Ordering::SeqCst) {
            return;
        }

        let zh = app
            .state::<AppState>()
            .settings
            .get()
            .locale
            .starts_with("zh");

        let pane = pane();
        let name = match (pane, zh) {
            (PermissionPane::Accessibility, true) => "辅助功能",
            (PermissionPane::Accessibility, false) => "Accessibility",
            (PermissionPane::DeviceControl, true) => "设备控制和数据访问",
            (PermissionPane::DeviceControl, false) => "Device Control and Data Access",
            (PermissionPane::ProtectionOverride, true) => "系统与 App 保护覆盖",
            (PermissionPane::ProtectionOverride, false) => "System & App Protection Override",
        };
        let (title, body, open_btn, later_btn) = if zh {
            let steps = if pane == PermissionPane::ProtectionOverride {
                "请在系统设置中添加 ClipLeaf，选择“覆盖系统保护”。如果已添加，请先移除，再重新添加。".to_owned()
            } else {
                format!("请在系统设置的“{name}”列表里打开 ClipLeaf。\n\n已经打开还是不行？先移除 ClipLeaf，再重新添加。")
            };
            (
                format!("需要{name}权限"),
                format!("内容已复制，可以手动粘贴。要自动粘贴，{steps}"),
                "打开系统设置",
                "稍后",
            )
        } else {
            let steps = if pane == PermissionPane::ProtectionOverride {
                "add ClipLeaf in System Settings and choose Override System Protections. If ClipLeaf is already listed, remove it first.".to_owned()
            } else {
                format!("turn on ClipLeaf in the {name} list in System Settings.\n\nAlready on but still not working? Remove ClipLeaf and add it again.")
            };
            (
                format!("{name} permission needed"),
                format!("Content copied. You can paste manually. To enable auto-paste, {steps}"),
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
pub use imp::{
    guide_reauthorization, is_trusted, paste_route, request_access, show_onboarding_when_trusted,
};

#[cfg(not(target_os = "macos"))]
pub fn is_trusted() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub fn request_access(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn show_onboarding_when_trusted(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_pane_changes_at_27_and_27_3() {
        assert_eq!(pane_for(13, 3), PermissionPane::Accessibility);
        assert_eq!(pane_for(26, 9), PermissionPane::Accessibility);
        assert_eq!(pane_for(27, 0), PermissionPane::DeviceControl);
        assert_eq!(pane_for(27, 2), PermissionPane::DeviceControl);
        assert_eq!(pane_for(27, 3), PermissionPane::ProtectionOverride);
        assert_eq!(pane_for(28, 0), PermissionPane::ProtectionOverride);
    }

    #[test]
    fn partial_access_requires_the_target_to_be_allowed() {
        assert_eq!(route_for(true, None, || unreachable!()), PasteRoute::System);
        assert_eq!(
            route_for(false, None, || unreachable!()),
            PasteRoute::Denied
        );
        assert_eq!(
            route_for(true, Some(true), || unreachable!()),
            PasteRoute::System
        );
        assert_eq!(
            route_for(false, Some(false), || unreachable!()),
            PasteRoute::Denied
        );
        assert_eq!(route_for(true, Some(false), || true), PasteRoute::Target);
        assert_eq!(route_for(true, Some(false), || false), PasteRoute::Denied);
    }
}
