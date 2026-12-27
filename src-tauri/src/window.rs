use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

pub(crate) mod placement;

pub const QUICKBAR_WINDOW_LABEL: &str = "main";
pub const SETTINGS_WINDOW_LABEL: &str = "settings";
pub const QUICKBAR_HIDDEN_EVENT: &str = "quickbar-hidden";
const TRAY_CLICK_AFTER_BLUR: Duration = Duration::from_millis(500);

static QUICKBAR_BLURRED_AT: Mutex<Option<Instant>> = Mutex::new(None);
#[cfg(any(windows, target_os = "macos"))]
static LAST_EXTERNAL_FOREGROUND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

pub type ForegroundWindowStore = Arc<Mutex<Option<isize>>>;
pub type QuickBarPanelStore = Arc<Mutex<QuickBarPanel>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QuickBarPanel {
    Recent,
    Pinned,
}

impl TryFrom<&str> for QuickBarPanel {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "recent" => Ok(Self::Recent),
            "pinned" => Ok(Self::Pinned),
            _ => Err(format!("Invalid QuickBar panel '{value}'")),
        }
    }
}

pub fn setup_windows(app: &AppHandle) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    setup_quickbar_macos(&quickbar)?;
    setup_quickbar_windows(&quickbar)?;
    #[cfg(target_os = "macos")]
    watch_foreground_app();
    register_quickbar_events(&quickbar);

    register_settings_events(&get_window(app, SETTINGS_WINDOW_LABEL)?);

    Ok(())
}

pub(crate) fn reopen_quickbar(app: &AppHandle) {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return;
    };
    if let Err(error) = show_quickbar(
        app,
        &state.quickbar_foreground_window,
        &state.quickbar_panel,
    ) {
        log::error!("Failed to reopen QuickBar: {error}");
    }
}

pub fn show_quickbar(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
) -> Result<(), String> {
    show_quickbar_with_panel(app, foreground_store, panel_store, QuickBarPanel::Recent)
}

pub fn set_active_quickbar_panel(panel_store: &QuickBarPanelStore, panel: QuickBarPanel) {
    *panel_store.lock().unwrap() = panel;
}

pub fn toggle_quickbar_with_panel(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
    panel: QuickBarPanel,
) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let visible = quickbar.is_visible().map_err(to_string)?;
    let focused = quickbar.is_focused().map_err(to_string)?;
    #[cfg(target_os = "linux")]
    let focused = focused || (visible && has_x11_focus(&quickbar).map_err(to_string)?);
    if visible && focused {
        if *panel_store.lock().unwrap() == panel {
            return hide_quickbar_and_restore(app, foreground_store);
        }
        *panel_store.lock().unwrap() = panel;
        return app
            .emit("quickbar-opened", serde_json::json!({ "panel": panel }))
            .map_err(to_string);
    }
    show_quickbar_with_panel(app, foreground_store, panel_store, panel)
}

pub fn toggle_quickbar_from_tray(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
) -> Result<(), String> {
    let blurred_at = QUICKBAR_BLURRED_AT.lock().unwrap().take();
    if blurred_at.is_some_and(|at| at.elapsed() < TRAY_CLICK_AFTER_BLUR) {
        return Ok(());
    }
    toggle_quickbar_with_panel(app, foreground_store, panel_store, QuickBarPanel::Recent)
}

pub fn show_quickbar_with_panel(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
    panel: QuickBarPanel,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    app.state::<crate::AppState>().sequence.cancel();
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;

    remember_foreground_window(foreground_store);
    placement::remember_drag(&quickbar);
    let geometry_changed = placement::restore(&quickbar)?;

    if quickbar.is_minimized().map_err(to_string)? {
        quickbar.unminimize().map_err(to_string)?;
    }
    quickbar.show().map_err(to_string)?;
    focus_quickbar(&quickbar)?;
    if geometry_changed {
        invalidate_panel_shadow(&quickbar);
    }
    *panel_store.lock().unwrap() = panel;
    crate::usage::opened(app, started.elapsed());
    app.emit("quickbar-opened", serde_json::json!({ "panel": panel }))
        .map_err(to_string)
}

pub fn hide_quickbar(app: &AppHandle) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    hide_quickbar_window(&quickbar)
}

pub fn hide_quickbar_and_restore(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    hide_quickbar_window(&quickbar)?;
    #[cfg(target_os = "macos")]
    {
        let settings_visible = match app.get_webview_window(SETTINGS_WINDOW_LABEL) {
            Some(window) => window.is_visible().map_err(to_string)?,
            None => false,
        };
        if !settings_visible {
            let target = *foreground_store.lock().unwrap();
            if let Err(error) = restore_recorded_foreground_window(target) {
                log::debug!("Did not restore previous app after QuickBar hide: {error}");
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = foreground_store;
    Ok(())
}

pub fn open_settings_window(app: &AppHandle, tab: Option<&str>) -> Result<(), String> {
    app.state::<crate::AppState>().sequence.cancel();
    let settings = get_window(app, SETTINGS_WINDOW_LABEL)?;

    if let Some(tab) = tab {
        settings.emit("settings-open-tab", tab).map_err(to_string)?;
    }

    settings.unminimize().map_err(to_string)?;
    settings.show().map_err(to_string)?;
    focus_settings_window(&settings)?;

    Ok(())
}

#[cfg(windows)]
pub fn restore_recorded_foreground_window(target: Option<isize>) -> Result<(), String> {
    let target = target
        .ok_or_else(|| "No foreground window was recorded before QuickBar opened".to_string())?;
    restore_foreground_window(target)
}

#[cfg(target_os = "macos")]
pub fn restore_recorded_foreground_window(target: Option<isize>) -> Result<(), String> {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

    let target = target
        .ok_or_else(|| "No foreground app was recorded before QuickBar opened".to_string())?;
    let pid = target as i32;

    let Some(running) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        return Err(format!("Recorded app (pid {pid}) is no longer running"));
    };

    if !running.activateWithOptions(NSApplicationActivationOptions::empty()) {
        return Err(format!("Failed to reactivate app (pid {pid})"));
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn has_x11_focus(window: &WebviewWindow) -> anyhow::Result<bool> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::ConnectionExt;

    let RawWindowHandle::Xlib(handle) = window.window_handle()?.as_raw() else {
        return Ok(false);
    };
    let id = handle.window as u32;
    let (connection, _) = x11rb::connect(None)?;
    let focus = connection.get_input_focus()?;
    let tree = connection.query_tree(id)?;
    let focus = focus.reply()?.focus;
    Ok(focus == id || tree.reply()?.children.contains(&focus))
}

fn register_quickbar_events(window: &WebviewWindow) {
    let window_for_event = window.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Err(e) = hide_quickbar_window(&window_for_event) {
                log::error!("Failed to hide QuickBar on close: {}", e);
            }
        }
        #[cfg(target_os = "linux")]
        tauri::WindowEvent::Focused(true) => placement::remember_drag(&window_for_event),
        tauri::WindowEvent::Focused(false) => {
            #[cfg(target_os = "linux")]
            match has_x11_focus(&window_for_event) {
                Ok(true) => return,
                Ok(false) => {}
                Err(error) => log::warn!("Failed to check QuickBar focus: {error}"),
            }
            *QUICKBAR_BLURRED_AT.lock().unwrap() = Some(Instant::now());
            if let Err(e) = hide_quickbar_window(&window_for_event) {
                log::error!("Failed to hide QuickBar on blur: {}", e);
            }
        }
        _ => {}
    });
}

#[cfg(target_os = "macos")]
pub(crate) fn invalidate_panel_shadow(window: &WebviewWindow) {
    match ns_window(window) {
        Ok(ns_window) => ns_window.invalidateShadow(),
        Err(e) => log::warn!("Failed to refresh panel shadow: {e}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn invalidate_panel_shadow(_window: &WebviewWindow) {}

fn hide_quickbar_window(window: &WebviewWindow) -> Result<(), String> {
    placement::remember_drag(window);
    window.hide().map_err(to_string)?;
    window.emit(QUICKBAR_HIDDEN_EVENT, ()).map_err(to_string)?;
    Ok(())
}

fn register_settings_events(window: &WebviewWindow) {
    let window_for_event = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = window_for_event.emit("settings-hidden", ());
            if let Err(e) = window_for_event.hide() {
                log::error!("Failed to hide settings window on close: {}", e);
            }
        }
    });
}

fn get_window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    app.get_webview_window(label)
        .ok_or_else(|| format!("Window '{label}' is not available"))
}

#[cfg(target_os = "macos")]
fn ns_window(window: &WebviewWindow) -> Result<&objc2_app_kit::NSWindow, String> {
    let raw = window.ns_window().map_err(to_string)? as *mut objc2_app_kit::NSWindow;
    unsafe {
        raw.as_ref()
            .ok_or_else(|| "macOS NSWindow pointer is null".to_string())
    }
}

fn quickbar_monitor(window: &WebviewWindow) -> Option<tauri::Monitor> {
    window
        .cursor_position()
        .ok()
        .and_then(|cursor| {
            #[cfg(target_os = "macos")]
            let cursor =
                cursor.to_logical::<f64>(window.primary_monitor().ok().flatten()?.scale_factor());
            #[cfg(target_os = "linux")]
            let cursor = cursor.to_logical::<f64>(window.scale_factor().ok()?);
            window.monitor_from_point(cursor.x, cursor.y).ok().flatten()
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
}

pub fn sequence_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    const WIDTH: f64 = 328.0;
    const HEIGHT: f64 = 100.0;
    const MARGIN: f64 = 18.0;
    let bar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let window = match app.get_webview_window("sequence") {
        Some(window) => window,
        None => tauri::WebviewWindowBuilder::new(app, "sequence", tauri::WebviewUrl::default())
            .title("ClipLeaf")
            .inner_size(WIDTH, HEIGHT)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .visible(false)
            .focused(false)
            .focusable(false)
            .build()
            .map_err(to_string)?,
    };
    window.set_ignore_cursor_events(true).map_err(to_string)?;
    if !bar.is_visible().map_err(to_string)? {
        return Err("QuickBar closed before starting the sequence".into());
    }
    let monitor = quickbar_monitor(&bar).ok_or("No monitor for paste progress")?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let x = area.position.x
        + (area.size.width as i32 - ((WIDTH + MARGIN) * scale).round() as i32).max(0);
    let y = area.position.y
        + (area.size.height as i32 - ((HEIGHT + MARGIN) * scale).round() as i32).max(0);
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(to_string)?;
    Ok(window)
}

#[tauri::command]
pub fn sequence_pointer_inside(window: WebviewWindow) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    let (x, y, width, height) = {
        let panel = ns_window(&window)?;
        let point = panel.mouseLocationOutsideOfEventStream();
        let size = panel.frame().size;
        (point.x, point.y, size.width, size.height)
    };
    #[cfg(not(target_os = "macos"))]
    let (x, y, width, height) = {
        let cursor = window.cursor_position().map_err(to_string)?;
        let origin = window.inner_position().map_err(to_string)?;
        let size = window.inner_size().map_err(to_string)?;
        (
            cursor.x - f64::from(origin.x),
            cursor.y - f64::from(origin.y),
            f64::from(size.width),
            f64::from(size.height),
        )
    };
    Ok((0.0..width).contains(&x) && (0.0..height).contains(&y))
}

pub fn show_sequence_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let handle = window.clone();
        run_action_on_main_thread(window.app_handle(), "show_sequence_window", move || {
            use objc2_app_kit::NSWindowCollectionBehavior;
            let panel = ns_window(&handle)?;
            panel.setHasShadow(true);
            panel.setHidesOnDeactivate(false);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            panel.orderFrontRegardless();
            panel.invalidateShadow();
            Ok(())
        })
    }
    #[cfg(not(target_os = "macos"))]
    window.show().map_err(to_string)
}

#[cfg(target_os = "macos")]
fn setup_quickbar_macos(window: &WebviewWindow) -> Result<(), String> {
    use objc2_app_kit::{NSFloatingWindowLevel, NSWindowCollectionBehavior};

    let ns_window = ns_window(window)?;

    window.set_shadow(true).map_err(to_string)?;

    window
        .set_visible_on_all_workspaces(true)
        .map_err(to_string)?;
    ns_window.setLevel(NSFloatingWindowLevel);
    ns_window.setHidesOnDeactivate(false);
    ns_window.setCollectionBehavior(
        NSWindowCollectionBehavior::Auxiliary
            | NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle,
    );

    log::info!("Configured QuickBar macOS floating window");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn setup_quickbar_macos(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn webview_hwnd(window: &WebviewWindow) -> Result<windows::Win32::Foundation::HWND, String> {
    use windows::Win32::Foundation::HWND;

    Ok(HWND(window.hwnd().map_err(to_string)?.0))
}

#[cfg(windows)]
fn setup_quickbar_windows(window: &WebviewWindow) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_TOOLWINDOW,
    };

    let hwnd = webview_hwnd(window)?;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let tool_window_style = style | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, tool_window_style);
        SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        )
        .map_err(to_string)?;
    }

    log::info!("Configured QuickBar Windows tool window style");
    watch_external_foreground_window()
}

#[cfg(windows)]
fn watch_external_foreground_window() -> Result<(), String> {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    use windows::Win32::UI::WindowsAndMessaging::{
        EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            HMODULE::default(),
            Some(record_external_foreground_window),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        return Err("Failed to watch Windows foreground window changes".to_string());
    }
    Ok(())
}

#[cfg(windows)]
unsafe extern "system" fn record_external_foreground_window(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    _object_id: i32,
    _child_id: i32,
    _thread_id: u32,
    _time: u32,
) {
    if !hwnd.is_invalid() && !is_taskbar_window(hwnd) {
        LAST_EXTERNAL_FOREGROUND.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn is_taskbar_window(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut class_name = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, &mut class_name) }.max(0) as usize;
    matches!(
        String::from_utf16_lossy(&class_name[..length]).as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

#[cfg(not(windows))]
fn setup_quickbar_windows(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

pub(crate) fn ensure_quickbar_hidden(app: &AppHandle) -> Result<(), String> {
    if get_window(app, QUICKBAR_WINDOW_LABEL)?
        .is_visible()
        .map_err(to_string)?
    {
        return Err("QuickBar is open".into());
    }
    Ok(())
}

pub fn active_paste_target(app: &AppHandle) -> Result<Option<isize>, String> {
    ensure_quickbar_hidden(app)?;
    #[cfg(target_os = "macos")]
    {
        let pid = frontmost_app_pid()
            .filter(|pid| *pid != std::process::id() as i32)
            .ok_or("No external paste target")?;
        Ok(Some(pid as isize))
    }
    #[cfg(windows)]
    {
        external_foreground()
            .map(|(window, _)| Some(window))
            .ok_or_else(|| "No external paste target".into())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(None)
    }
}

#[cfg(windows)]
pub(crate) fn window_process_id(window: isize) -> Option<u32> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

#[cfg(windows)]
pub(crate) fn external_foreground() -> Option<(isize, u32)> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let foreground = unsafe { GetForegroundWindow() };
    let process_id = window_process_id(foreground.0 as isize)?;
    (!foreground.is_invalid() && process_id != std::process::id() && !is_taskbar_window(foreground))
        .then_some((foreground.0 as isize, process_id))
}

#[cfg(windows)]
fn remember_foreground_window(store: &ForegroundWindowStore) {
    let target = external_foreground()
        .map(|(window, _)| window)
        .unwrap_or_else(|| LAST_EXTERNAL_FOREGROUND.load(std::sync::atomic::Ordering::Relaxed));

    if target == 0 {
        log::warn!("No Windows foreground window to record");
        *store.lock().unwrap() = None;
        return;
    }
    *store.lock().unwrap() = Some(target);
    log::debug!("Recorded Windows foreground window before QuickBar show");
}

#[cfg(target_os = "macos")]
fn watch_foreground_app() {
    use objc2_app_kit::{
        NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
        NSWorkspaceDidActivateApplicationNotification,
    };
    use objc2_foundation::{NSNotification, NSOperationQueue};
    use std::ptr::NonNull;
    use std::sync::atomic::Ordering;

    let own_pid = std::process::id() as i32;
    if let Some(pid) = frontmost_app_pid().filter(|&pid| pid > 0 && pid != own_pid) {
        LAST_EXTERNAL_FOREGROUND.store(pid as isize, Ordering::Relaxed);
    }
    let callback = block2::RcBlock::new(move |event: NonNull<NSNotification>| {
        let Some(value) = (unsafe { event.as_ref() })
            .userInfo()
            .and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }))
        else {
            return;
        };
        let Some(running) = value.downcast_ref::<NSRunningApplication>() else {
            return;
        };
        let pid = running.processIdentifier();
        if pid > 0 && pid != own_pid && frontmost_app_pid() == Some(pid) {
            LAST_EXTERNAL_FOREGROUND.store(pid as isize, Ordering::Relaxed);
        }
    });
    unsafe {
        let _observer = NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &callback,
            );
    }
}

#[cfg(target_os = "macos")]
fn remember_foreground_window(store: &ForegroundWindowStore) {
    use objc2_app_kit::NSWorkspace;

    let workspace = NSWorkspace::sharedWorkspace();
    let Some(front) = workspace.frontmostApplication() else {
        log::warn!("No frontmost macOS application to record");
        return;
    };

    let pid = front.processIdentifier();
    if pid == std::process::id() as i32 {
        let last = LAST_EXTERNAL_FOREGROUND.load(std::sync::atomic::Ordering::Relaxed);
        if last != 0 {
            *store.lock().unwrap() = Some(last);
        }
        return;
    }

    *store.lock().unwrap() = Some(pid as isize);
    log::debug!("Recorded frontmost macOS app pid {pid} before QuickBar show");
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn remember_foreground_window(_store: &ForegroundWindowStore) {}

#[cfg(windows)]
fn restore_foreground_window(target: isize) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
    };

    let hwnd = HWND(target as *mut c_void);

    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return Err("Recorded foreground window no longer exists".to_string());
        }

        if SetForegroundWindow(hwnd).as_bool() {
            return Ok(());
        }

        let current_thread = GetCurrentThreadId();
        let target_thread = GetWindowThreadProcessId(hwnd, None);
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(foreground, None)
        };

        let attached_target = target_thread != 0
            && target_thread != current_thread
            && AttachThreadInput(current_thread, target_thread, true).as_bool();
        let attached_foreground = foreground_thread != 0
            && foreground_thread != current_thread
            && foreground_thread != target_thread
            && AttachThreadInput(current_thread, foreground_thread, true).as_bool();

        let restored = SetForegroundWindow(hwnd).as_bool();

        if attached_foreground {
            let _ = AttachThreadInput(current_thread, foreground_thread, false);
        }
        if attached_target {
            let _ = AttachThreadInput(current_thread, target_thread, false);
        }

        if restored {
            Ok(())
        } else {
            Err("SetForegroundWindow failed for recorded foreground window".to_string())
        }
    }
}

#[cfg(target_os = "macos")]
pub fn frontmost_app_pid() -> Option<i32> {
    use objc2_app_kit::NSWorkspace;

    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
}

#[cfg(target_os = "macos")]
fn focus_quickbar(window: &WebviewWindow) -> Result<(), String> {
    let ns_window = ns_window(window)?;
    ns_window.orderFrontRegardless();
    ns_window.makeKeyAndOrderFront(None);
    window.set_focus().map_err(to_string)
}

#[cfg(not(target_os = "macos"))]
fn focus_quickbar(window: &WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(to_string)
}

fn focus_settings_window(window: &WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(to_string)
}

pub(crate) fn run_action_on_main_thread<F>(
    app: &AppHandle,
    command_name: &'static str,
    action: F,
) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String> + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();

    app.run_on_main_thread(move || {
        let _ = sender.send(action());
    })
    .map_err(|e| format!("Failed to schedule {command_name} on main thread: {e}"))?;

    receiver
        .recv_timeout(Duration::from_secs(5))
        .map_err(|e| format!("Timed out waiting for {command_name} on main thread: {e}"))?
}

fn to_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}
