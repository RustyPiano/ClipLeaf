use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AccessLevel {
    Full,
    Partial,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PermissionPane {
    Accessibility,
    DeviceControl,
    ProtectionOverride,
}

#[derive(Clone, Copy, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccessibilityInfo {
    pub pane: PermissionPane,
    pub level: AccessLevel,
}

fn pane_for(major: isize, minor: isize) -> PermissionPane {
    match (major, minor) {
        (..=26, _) => PermissionPane::Accessibility,
        (27, ..=2) => PermissionPane::DeviceControl,
        _ => PermissionPane::ProtectionOverride,
    }
}

fn classify(any: bool, all: Option<bool>) -> AccessLevel {
    if all.unwrap_or(any) {
        AccessLevel::Full
    } else if any {
        AccessLevel::Partial
    } else {
        AccessLevel::Missing
    }
}

#[cfg(target_os = "macos")]
pub fn is_trusted() -> bool {
    level() == AccessLevel::Full
}

pub fn info() -> AccessibilityInfo {
    AccessibilityInfo {
        pane: pane(),
        level: level(),
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::{NSDictionary, NSNumber, NSProcessInfo, NSString};

    use super::{classify, pane_for, AccessLevel, PermissionPane};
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

    pub fn pane() -> PermissionPane {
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

    pub fn level() -> AccessLevel {
        let all = target_options().map(|options| check(Some(options), false));
        let any = all == Some(true) || unsafe { AXIsProcessTrusted() };
        classify(any, all)
    }

    pub fn can_paste_to(pid: i32) -> bool {
        let Some((key, _)) = target_options() else {
            return unsafe { AXIsProcessTrusted() };
        };
        let identifier = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .and_then(|application| application.bundleIdentifier());
        match identifier {
            Some(id) if !id.is_empty() => check(Some((key, &id)), false),
            _ => super::is_trusted(),
        }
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
        let trusted = check(target, target.is_some());
        if !trusted {
            open_settings(app)?;
        }
        let handle = app.clone();
        window::run_action_on_main_thread(app, "request_access", move || {
            if trusted {
                REQUEST.fetch_add(1, Ordering::SeqCst);
                return finish(&handle, true);
            }
            let origin = window::show_accessibility_guide(&handle, pane())?;
            let request = REQUEST.fetch_add(1, Ordering::SeqCst) + 1;
            tauri::async_runtime::spawn(watch(handle, request, origin));
            Ok(())
        })
    }

    async fn watch(app: AppHandle, request: u64, mut origin: Option<objc2_foundation::NSPoint>) {
        let active = move |app: &AppHandle| {
            REQUEST.load(Ordering::SeqCst) == request
                && app
                    .get_webview_window(window::ACCESSIBILITY_WINDOW_LABEL)
                    .is_some()
        };
        let start = Instant::now();
        let deadline = start + WATCH_LIMIT;
        let mut previous = None;
        let granted = loop {
            tokio::time::sleep(WATCH_INTERVAL).await;
            if !active(&app) {
                return;
            }
            if Instant::now() >= deadline {
                break false;
            }
            let current = level();
            if current == AccessLevel::Full {
                break true;
            }
            if let Some(initial) = origin.filter(|_| start.elapsed() < Duration::from_secs(6)) {
                if let Some(bounds) = window::guide::settings_window() {
                    origin = None;
                    let handle = app.clone();
                    if let Err(error) = app.run_on_main_thread(move || {
                        if !active(&handle) {
                            return;
                        }
                        if let Err(error) =
                            window::position_accessibility_guide(&handle, initial, bounds)
                        {
                            log::warn!("Failed to place permission guide: {error}");
                        }
                    }) {
                        log::error!("Failed to schedule permission guide positioning: {error}");
                    }
                }
            }
            if previous != Some(current) && active(&app) {
                if let Err(error) = app.emit_to(
                    window::ACCESSIBILITY_WINDOW_LABEL,
                    "accessibility-level",
                    current,
                ) {
                    log::error!("Failed to update permission guide: {error}");
                }
                previous = Some(current);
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
pub use imp::{can_paste_to, guide_reauthorization, level, pane, request_access};

#[cfg(not(target_os = "macos"))]
pub fn level() -> AccessLevel {
    classify(true, None)
}

#[cfg(not(target_os = "macos"))]
pub fn pane() -> PermissionPane {
    pane_for(0, 0)
}

#[cfg(not(target_os = "macos"))]
pub fn request_access(_app: &tauri::AppHandle) -> Result<(), String> {
    Ok(())
}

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
    fn trust_requires_all_targets_when_supported() {
        assert_eq!(classify(true, None), AccessLevel::Full);
        assert_eq!(classify(false, None), AccessLevel::Missing);
        assert_eq!(classify(true, Some(true)), AccessLevel::Full);
        assert_eq!(classify(true, Some(false)), AccessLevel::Partial);
        assert_eq!(classify(false, Some(false)), AccessLevel::Missing);
    }
}
