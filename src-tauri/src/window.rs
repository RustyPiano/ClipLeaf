use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

pub const QUICKBAR_WINDOW_LABEL: &str = "main";
pub const QUICKBAR_HIDDEN_EVENT: &str = "quickbar-hidden";
const TRAY_CLICK_AFTER_BLUR: Duration = Duration::from_millis(500);

#[cfg(any(target_os = "macos", test))]
pub(crate) mod guide;
#[cfg(windows)]
mod input;
#[cfg(target_os = "macos")]
mod panel;
#[cfg(target_os = "macos")]
mod pinch;
pub(crate) mod placement;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod target;
#[cfg(windows)]
mod win_focus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct QuickBarSession {
    generation: u64,
    open: bool,
}

static QUICKBAR_SESSION: Mutex<QuickBarSession> = Mutex::new(QuickBarSession {
    generation: 0,
    open: false,
});

impl QuickBarSession {
    pub(crate) fn current() -> Self {
        *QUICKBAR_SESSION.lock().unwrap()
    }

    pub(crate) fn opened() -> Result<Self, String> {
        let session = Self::current();
        if !session.open {
            return Err(crate::paste::USE_CANCELLED.into());
        }
        Ok(session)
    }

    pub(crate) fn check(self) -> Result<(), String> {
        if self != Self::current() {
            return Err(crate::paste::USE_CANCELLED.into());
        }
        Ok(())
    }

    fn transition(&mut self, open: bool) {
        self.generation = self.generation.wrapping_add(1);
        self.open = open;
    }
}

static WINDOW_PINNED: AtomicBool = AtomicBool::new(false);
static WINDOW_HELD: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn set_window_held(held: bool) {
    WINDOW_HELD.store(held, Ordering::SeqCst);
}

fn keep_window_open() -> bool {
    window_pinned() || WINDOW_HELD.load(Ordering::SeqCst)
}

static TEMPORARY_HOLD: AtomicBool = AtomicBool::new(false);

pub(crate) fn window_pinned() -> bool {
    WINDOW_PINNED.load(Ordering::SeqCst)
}

#[tauri::command]
pub async fn set_quickbar_keep_open(app: AppHandle, enabled: bool) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        return Err("Keep open is unavailable on Linux".into());
    }
    let window = get_window(&app, QUICKBAR_WINDOW_LABEL)?;
    run_action_on_main_thread(&app, "set_quickbar_keep_open", move || {
        if !window.is_visible().map_err(to_string)? {
            return Err("QuickBar is closed".into());
        }
        WINDOW_PINNED.store(enabled, Ordering::SeqCst);
        Ok(())
    })
}

#[tauri::command]
pub async fn quickbar_target_name(
    state: tauri::State<'_, crate::AppState>,
) -> Result<Option<String>, String> {
    let id = *state.quickbar_foreground_window.lock().unwrap();
    #[cfg(any(windows, target_os = "macos"))]
    if let Some(id) = id {
        return tauri::async_runtime::spawn_blocking(move || target::name(id))
            .await
            .map_err(to_string)?;
    }
    #[cfg(target_os = "linux")]
    let _ = id;
    Ok(None)
}

pub(crate) fn with_quickbar_open<T>(
    app: &AppHandle,
    action: impl FnOnce(&WebviewWindow) -> Result<T, String>,
    hide_on: impl FnOnce(&T) -> bool,
) -> Result<T, String> {
    let window = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    if TEMPORARY_HOLD.swap(true, Ordering::SeqCst) {
        return Err("QuickBar is busy".into());
    }
    let session = QuickBarSession::current();
    let result = action(&window);
    let hide = result.as_ref().is_ok_and(hide_on);
    let finished = run_action_on_main_thread(app, "finish_quickbar_action", move || {
        if session.check().is_err() {
            return Ok(());
        }
        if hide {
            hide_quickbar_window(&window, HideReason::Use).map(|_| ())
        } else {
            #[cfg(windows)]
            if input::session_active() && !input::focus_taken() {
                return Ok(());
            }
            focus_quickbar(&window)
        }
    });
    TEMPORARY_HOLD.store(false, Ordering::SeqCst);
    finished?;
    result
}

pub(crate) fn with_quickbar_dialog<T>(
    app: &AppHandle,
    action: impl FnOnce(&WebviewWindow) -> Result<T, String>,
) -> Result<T, String> {
    #[cfg(target_os = "macos")]
    let action = |window: &WebviewWindow| {
        let own_pid = std::process::id() as i32;
        let previous = frontmost_app_pid().filter(|&pid| pid != own_pid);
        activate_for_dialog(app)?;
        let result = action(window);
        if let Some(pid) = previous {
            let restored = run_action_on_main_thread(app, "restore_after_dialog", move || {
                if frontmost_app_pid() == Some(own_pid) {
                    restore_recorded_foreground_window(Some(pid as isize))?;
                }
                Ok(())
            });
            if let Err(error) = restored {
                log::error!("Could not restore the foreground app after a dialog: {error}");
                return result;
            }
            let deadline = Instant::now() + Duration::from_millis(500);
            while frontmost_app_pid() == Some(own_pid) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        result
    };
    with_quickbar_open(app, action, |_| false)
}

#[cfg(target_os = "macos")]
pub(crate) fn activate_for_dialog(app: &AppHandle) -> Result<(), String> {
    run_action_on_main_thread(app, "activate_for_dialog", || {
        use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

        let current = NSRunningApplication::currentApplication();
        if !current.isActive()
            && !current.activateWithOptions(NSApplicationActivationOptions::empty())
        {
            return Err("Could not activate ClipLeaf for file dialog".into());
        }
        Ok(())
    })
}

pub fn save_destination(
    app: &AppHandle,
    name: &str,
    extension: &str,
) -> Result<Option<std::path::PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    with_quickbar_dialog(app, |window| {
        app.dialog()
            .file()
            .set_parent(window)
            .set_file_name(name)
            .add_filter(extension.to_uppercase(), &[extension])
            .blocking_save_file()
            .map(|file| file.into_path().map_err(|e| e.to_string()))
            .transpose()
    })
}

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
    register_quickbar_events(&quickbar);

    #[cfg(windows)]
    if let Err(error) = input::install(
        app,
        webview_hwnd(&quickbar)?.0 as isize,
        app.state::<crate::AppState>()
            .settings
            .get()
            .win_v_opens_quickbar,
    ) {
        log::error!("Failed to install QuickBar Windows input hooks: {error}");
    }

    #[cfg(target_os = "macos")]
    target::watch(app);
    #[cfg(windows)]
    target::watch(app)?;

    Ok(())
}

pub(crate) fn reopen_quickbar(app: &AppHandle) {
    if TEMPORARY_HOLD.load(Ordering::SeqCst) || WINDOW_HELD.load(Ordering::SeqCst) {
        return;
    }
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
    if TEMPORARY_HOLD.load(Ordering::SeqCst) {
        return Ok(());
    }
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let visible = quickbar.is_visible().map_err(to_string)?;
    let focused = quickbar.is_focused().map_err(to_string)?;
    #[cfg(target_os = "linux")]
    let focused = focused || (visible && has_x11_focus(&quickbar).map_err(to_string)?);
    let no_focus_open = {
        #[cfg(windows)]
        {
            visible && !focused && !window_pinned() && input::session_active()
        }
        #[cfg(not(windows))]
        {
            false
        }
    };
    if visible && (focused || no_focus_open) {
        if !app
            .state::<crate::AppState>()
            .settings
            .get()
            .onboarding_completed
        {
            return quickbar.emit("onboarding-open", ()).map_err(to_string);
        }
        if window_pinned() || *panel_store.lock().unwrap() == panel {
            return hide_quickbar_and_restore(app, foreground_store);
        }
        QUICKBAR_SESSION.lock().unwrap().transition(true);
        *panel_store.lock().unwrap() = panel;
        return app
            .emit(
                "quickbar-opened",
                serde_json::json!({ "panel": panel, "unfocused": no_focus_open, "captureFailed": app.state::<crate::AppState>().capture_failed.load(Ordering::SeqCst) }),
            )
            .map_err(to_string);
    }
    show_quickbar_with_panel(app, foreground_store, panel_store, panel)
}

pub fn toggle_quickbar_from_tray(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
) -> Result<(), String> {
    if window_pinned() && !TEMPORARY_HOLD.load(Ordering::SeqCst) {
        return hide_quickbar_and_restore(app, foreground_store);
    }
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
    show_quickbar_internal(app, foreground_store, panel_store, panel, false)
}

pub fn show_quickbar_focused(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
    panel: QuickBarPanel,
) -> Result<(), String> {
    show_quickbar_internal(app, foreground_store, panel_store, panel, true)
}

fn show_quickbar_internal(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
    panel_store: &QuickBarPanelStore,
    panel: QuickBarPanel,
    force_focus: bool,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    app.state::<crate::AppState>().sequence.pause();
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;

    if window_pinned() && quickbar.is_visible().map_err(to_string)? {
        focus_quickbar(&quickbar)?;
        return quickbar
            .emit("quickbar-focus-search", ())
            .map_err(to_string);
    }
    QUICKBAR_SESSION.lock().unwrap().transition(true);
    remember_foreground_window(foreground_store);
    placement::remember_drag(&quickbar);
    let geometry_changed = placement::restore(&quickbar)?;

    if quickbar.is_minimized().map_err(to_string)? {
        quickbar.unminimize().map_err(to_string)?;
    }
    let opened_unfocused = {
        #[cfg(windows)]
        {
            let panel_hwnd = webview_hwnd(&quickbar)?.0 as isize;
            let foreground = win_focus::foreground();
            let target = *foreground_store.lock().unwrap();
            let onboarding_completed = app
                .state::<crate::AppState>()
                .settings
                .get()
                .onboarding_completed;
            let no_focus = !force_focus
                && onboarding_completed
                && input::available()
                && target == Some(foreground)
                && win_focus::can_open_without_focus(foreground, panel_hwnd);
            win_focus::no_activate(panel_hwnd, no_focus)?;
            if no_focus {
                win_focus::set_visible_no_activate(panel_hwnd, true)?;
                input::begin_session(foreground);
            } else {
                input::direct_show();
                quickbar.show().map_err(to_string)?;
                focus_quickbar(&quickbar)?;
            }
            no_focus
        }
        #[cfg(not(windows))]
        {
            let _ = force_focus;
            #[cfg(target_os = "macos")]
            show_quickbar_macos(&quickbar)?;
            #[cfg(not(target_os = "macos"))]
            {
                quickbar.show().map_err(to_string)?;
                focus_quickbar(&quickbar)?;
            }
            false
        }
    };
    if geometry_changed {
        invalidate_panel_shadow(&quickbar);
    }
    set_window_held(false);
    *panel_store.lock().unwrap() = panel;
    crate::usage::opened(app, started.elapsed());
    app.emit(
        "quickbar-opened",
        serde_json::json!({ "panel": panel, "unfocused": opened_unfocused, "captureFailed": app.state::<crate::AppState>().capture_failed.load(Ordering::SeqCst) }),
    )
    .map_err(to_string)
}

pub fn hide_quickbar_and_restore(
    app: &AppHandle,
    foreground_store: &ForegroundWindowStore,
) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    hide_quickbar_window(&quickbar, HideReason::Dismiss)?;
    restore_after_hide(foreground_store);
    Ok(())
}

pub(crate) fn finish_quickbar_use(
    app: &AppHandle,
    mut session: QuickBarSession,
    restore: bool,
) -> Result<QuickBarSession, String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let handle = app.clone();
    run_action_on_main_thread(app, "finish_quickbar_use", move || {
        session.check()?;
        if hide_quickbar_window(&quickbar, HideReason::Use)? {
            session.transition(false);
            if restore {
                restore_after_hide(&handle.state::<crate::AppState>().quickbar_foreground_window);
            }
        }
        Ok(session)
    })
}

fn restore_after_hide(foreground_store: &ForegroundWindowStore) {
    #[cfg(target_os = "macos")]
    {
        let target = *foreground_store.lock().unwrap();
        if let Err(error) = restore_recorded_foreground_window(target) {
            log::debug!("Did not restore previous app after QuickBar hide: {error}");
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = foreground_store;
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
    if frontmost_app_pid() == Some(pid) {
        return Ok(());
    }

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
            if TEMPORARY_HOLD.load(Ordering::SeqCst) {
                return;
            }
            if let Err(e) = hide_quickbar_window(&window_for_event, HideReason::Dismiss) {
                log::error!("Failed to hide QuickBar on close: {}", e);
            }
        }
        #[cfg(windows)]
        tauri::WindowEvent::Focused(true) => input::mark_focus_taken(),
        #[cfg(target_os = "linux")]
        tauri::WindowEvent::Focused(true) => placement::remember_drag(&window_for_event),
        tauri::WindowEvent::Focused(false) if !TEMPORARY_HOLD.load(Ordering::SeqCst) => {
            #[cfg(windows)]
            if input::session_active() && !input::focus_taken() {
                return;
            }
            if let Err(e) = hide_quickbar_window(&window_for_event, HideReason::Blur) {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum HideReason {
    Dismiss,
    Blur,
    #[cfg(any(target_os = "macos", test))]
    AppSwitch,
    #[cfg(any(target_os = "macos", test))]
    OutsideClick,
    Use,
}

impl HideReason {
    fn should_hide(self, keep_open: bool) -> bool {
        !keep_open || self == Self::Dismiss
    }

    #[cfg(any(target_os = "macos", test))]
    fn current_focus_loss(self, visible: bool, key: bool) -> bool {
        visible && (matches!(self, Self::AppSwitch | Self::OutsideClick) || !key)
    }
}

fn hide_quickbar_window(window: &WebviewWindow, reason: HideReason) -> Result<bool, String> {
    if !reason.should_hide(keep_window_open()) {
        return Ok(false);
    }
    if !matches!(reason, HideReason::Use | HideReason::Dismiss) {
        #[cfg(target_os = "linux")]
        if has_x11_focus(window).map_err(to_string)? {
            return Ok(false);
        }
        #[cfg(target_os = "macos")]
        if !reason.current_focus_loss(
            window.is_visible().map_err(to_string)?,
            window.is_focused().map_err(to_string)?,
        ) {
            return Ok(false);
        }
        *QUICKBAR_BLURRED_AT.lock().unwrap() = Some(Instant::now());
    }
    {
        let mut session = QUICKBAR_SESSION.lock().unwrap();
        if !session.open {
            return Ok(false);
        }
        session.transition(false);
    }
    crate::shortcuts::hold::cancel();
    window.state::<crate::AppState>().sequence.discard_paused();
    placement::remember_drag(window);
    #[cfg(windows)]
    {
        let shown_without_focus = input::session_active();
        input::end_session(reason == HideReason::Use);
        if shown_without_focus {
            let panel = webview_hwnd(window)?.0 as isize;
            win_focus::set_visible_no_activate(panel, false)?;
            if let Err(error) = win_focus::no_activate(panel, false) {
                log::warn!("Failed to clear QuickBar activation style: {error}");
            }
        } else {
            window.hide().map_err(to_string)?;
        }
    }
    #[cfg(not(windows))]
    window.hide().map_err(to_string)?;
    WINDOW_PINNED.store(false, Ordering::SeqCst);
    set_window_held(false);
    window.emit(QUICKBAR_HIDDEN_EVENT, ()).map_err(to_string)?;
    Ok(true)
}

pub(crate) fn get_window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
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

pub(crate) fn floating_window(
    app: &AppHandle,
    label: &str,
    width: f64,
    height: f64,
    interactive: bool,
) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::default())
        .title("ClipLeaf")
        .inner_size(width, height)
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
        .accept_first_mouse(interactive)
        .build()
        .map_err(to_string)
}

#[cfg(target_os = "macos")]
pub const ACCESSIBILITY_WINDOW_LABEL: &str = "accessibility";

#[cfg(target_os = "macos")]
pub fn show_accessibility_guide(
    app: &AppHandle,
    pane: crate::accessibility::PermissionPane,
) -> Result<Option<objc2_foundation::NSPoint>, String> {
    use crate::accessibility::PermissionPane;
    let bar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    if window_pinned() && bar.is_visible().map_err(to_string)? {
        hide_quickbar_window(&bar, HideReason::Dismiss)?;
    }
    if app.get_webview_window(ACCESSIBILITY_WINDOW_LABEL).is_some() {
        return Ok(None);
    }
    let (width, height) = match pane {
        PermissionPane::Accessibility => (176.0, 216.0),
        PermissionPane::DeviceControl => (196.0, 206.0),
        PermissionPane::ProtectionOverride => {
            let chinese = app.state::<crate::AppState>().settings.get().locale == "zh-CN";
            (312.0, if chinese { 224.0 } else { 264.0 })
        }
    };
    let monitor = quickbar_monitor(&bar).ok_or("No monitor for permission guide")?;
    let guide = floating_window(app, ACCESSIBILITY_WINDOW_LABEL, width, height, true)?;
    let panel = ns_window(&guide)?;
    let settings = guide::settings_window();
    if let Some(bounds) = settings {
        guide::place(panel, bounds)?;
    } else {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let x = area.position.x + (10.0 * scale).round() as i32;
        let y = area.position.y
            + (area.size.height as i32 - (height * scale).round() as i32).max(0) / 2;
        guide
            .set_position(PhysicalPosition::new(x, y))
            .map_err(to_string)?;
    }
    show_floating_panel(&guide)?;
    Ok(settings.is_none().then(|| panel.frame().origin))
}

#[cfg(target_os = "macos")]
pub fn position_accessibility_guide(
    app: &AppHandle,
    origin: objc2_foundation::NSPoint,
    bounds: guide::Bounds,
) -> Result<(), String> {
    let guide = get_window(app, ACCESSIBILITY_WINDOW_LABEL)?;
    let panel = ns_window(&guide)?;
    if panel.frame().origin == origin {
        guide::place(panel, bounds)?;
    }
    Ok(())
}

pub fn sequence_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    const WIDTH: f64 = 328.0;
    const HEIGHT: f64 = 100.0;
    const MARGIN: f64 = 18.0;
    let bar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let window = floating_window(app, "sequence", WIDTH, HEIGHT, false)?;
    window.set_ignore_cursor_events(true).map_err(to_string)?;
    if !bar.is_visible().map_err(to_string)? {
        return Err(crate::paste::USE_CANCELLED.into());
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
        show_floating_panel(window)
    }
    #[cfg(not(target_os = "macos"))]
    window.show().map_err(to_string)
}

#[cfg(target_os = "macos")]
fn show_floating_panel(window: &WebviewWindow) -> Result<(), String> {
    use objc2_app_kit::NSWindowCollectionBehavior;
    let panel = ns_window(window)?;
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
}

#[cfg(target_os = "macos")]
fn show_quickbar_macos(window: &WebviewWindow) -> Result<(), String> {
    use objc2_app_kit::{NSAnimatablePropertyContainer, NSAnimationContext, NSWorkspace};

    pinch::listen();
    let panel = ns_window(window)?;
    if panel.isVisible() || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    {
        panel.setAlphaValue(1.0);
        return focus_quickbar(window);
    }
    panel.setAlphaValue(0.0);
    focus_quickbar(window)?;
    NSAnimationContext::beginGrouping();
    NSAnimationContext::currentContext().setDuration(0.13);
    panel.animator().setAlphaValue(1.0);
    NSAnimationContext::endGrouping();
    Ok(())
}

#[cfg(target_os = "macos")]
fn setup_quickbar_macos(window: &WebviewWindow) -> Result<(), String> {
    use objc2_app_kit::{
        NSFloatingWindowLevel, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    };

    let ns_window = ns_window(window)?;

    panel::install(ns_window)?;
    tauri::Webview::set_focus(window.as_ref()).map_err(to_string)?;
    window.set_shadow(true).map_err(to_string)?;

    window
        .set_visible_on_all_workspaces(true)
        .map_err(to_string)?;
    ns_window.setLevel(NSFloatingWindowLevel);
    ns_window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    ns_window.setHidesOnDeactivate(false);
    ns_window.setCollectionBehavior(
        NSWindowCollectionBehavior::Auxiliary
            | NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle,
    );

    log::info!("Configured nonactivating QuickBar panel");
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
    Ok(())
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

pub fn previous_quickbar_focused(app: &AppHandle) -> Result<Option<bool>, String> {
    if TEMPORARY_HOLD.load(Ordering::SeqCst) {
        return Ok(None);
    }
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    let focused = quickbar.is_focused().map_err(to_string)?;
    #[cfg(windows)]
    if !focused
        && !window_pinned()
        && input::session_active()
        && quickbar.is_visible().map_err(to_string)?
    {
        return Ok(Some(true));
    }
    Ok(Some(focused))
}

pub fn active_paste_target(app: &AppHandle) -> Result<Option<isize>, String> {
    if !keep_window_open()
        && get_window(app, QUICKBAR_WINDOW_LABEL)?
            .is_visible()
            .map_err(to_string)?
    {
        return Err("QuickBar is open".into());
    }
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
            .map(Some)
            .ok_or_else(|| "No external paste target".into())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(None)
    }
}

#[cfg(windows)]
pub(crate) fn external_foreground() -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let foreground = unsafe { GetForegroundWindow() };
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(foreground, Some(&mut process_id)) };
    (!foreground.is_invalid()
        && process_id != 0
        && process_id != std::process::id()
        && !is_taskbar_window(foreground))
    .then_some(foreground.0 as isize)
}

#[cfg(windows)]
fn remember_foreground_window(store: &ForegroundWindowStore) {
    let target = external_foreground()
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
fn remember_foreground_window(store: &ForegroundWindowStore) {
    let Some(pid) = frontmost_app_pid() else {
        *store.lock().unwrap() = None;
        log::warn!("No frontmost macOS application to record");
        return;
    };

    if pid == std::process::id() as i32 {
        let last = LAST_EXTERNAL_FOREGROUND.load(Ordering::Relaxed);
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
    ns_window.makeKeyWindow();
    Ok(())
}

#[cfg(windows)]
fn focus_quickbar(window: &WebviewWindow) -> Result<(), String> {
    let panel = webview_hwnd(window)?.0 as isize;
    win_focus::no_activate(panel, false)?;
    win_focus::activate(panel)?;
    window.set_focus().map_err(to_string)?;
    input::mark_focus_taken();
    Ok(())
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn focus_quickbar(window: &WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(to_string)
}

#[cfg(windows)]
pub(crate) fn activate_quickbar_for_input(
    app: &AppHandle,
    focus_search: bool,
) -> Result<(), String> {
    let window = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    focus_quickbar(&window)?;
    if focus_search {
        window
            .emit("quickbar-focus-search", ())
            .map_err(to_string)?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn hide_quickbar_from_input(app: &AppHandle) -> Result<(), String> {
    let quickbar = get_window(app, QUICKBAR_WINDOW_LABEL)?;
    if !quickbar.is_visible().map_err(to_string)? {
        return Ok(());
    }
    hide_quickbar_window(&quickbar, HideReason::Blur).map(|_| ())
}

#[cfg(windows)]
pub(crate) fn target_kept_focus(foreground: Option<isize>) -> bool {
    input::take_last_hidden_kept(foreground)
}

pub fn set_win_v_opens_quickbar(enabled: bool) {
    #[cfg(windows)]
    input::set_win_v_enabled(enabled);
    #[cfg(not(windows))]
    let _ = enabled;
}

#[tauri::command]
pub async fn request_quickbar_focus(app: AppHandle) -> Result<(), String> {
    let app_for_action = app.clone();
    run_action_on_main_thread(&app, "request_quickbar_focus", move || {
        #[cfg(windows)]
        {
            if !input::session_active() || input::focus_taken() {
                return Ok(());
            }
            activate_quickbar_for_input(&app_for_action, false)
        }
        #[cfg(not(windows))]
        {
            let _ = &app_for_action;
            Ok(())
        }
    })
}

#[tauri::command]
pub fn set_quickbar_search_focus(focused: bool) -> Result<(), String> {
    #[cfg(windows)]
    input::search_focus(focused);
    #[cfg(not(windows))]
    let _ = focused;
    Ok(())
}

pub(crate) fn run_action_on_main_thread<T: Send + 'static, F>(
    app: &AppHandle,
    command_name: &'static str,
    action: F,
) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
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

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn check_recorded_target(
    app: &AppHandle,
    foreground: Option<isize>,
) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    if window_pinned() && *state.quickbar_foreground_window.lock().unwrap() != foreground {
        return Err("Paste target changed".into());
    }
    Ok(())
}

fn to_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_use_that_hides_quickbar_can_continue_after_hide() {
        QUICKBAR_SESSION.lock().unwrap().transition(true);
        let original = QuickBarSession::opened().unwrap();
        assert!(!HideReason::Use.should_hide(true));
        original.check().unwrap();
        let mut own_hide = original;
        own_hide.transition(false);
        QUICKBAR_SESSION.lock().unwrap().transition(false);
        own_hide.check().unwrap();
        assert!(QuickBarSession::opened().is_err());
        assert!(original.check().is_err());
        QUICKBAR_SESSION.lock().unwrap().transition(true);
        assert!(original.check().is_err());
        QUICKBAR_SESSION.lock().unwrap().transition(false);
        assert!(own_hide.check().is_err());
    }

    #[test]
    fn held_or_pinned_window_survives_blur_and_use_until_dismissed() {
        for reason in [
            HideReason::Blur,
            HideReason::AppSwitch,
            HideReason::OutsideClick,
            HideReason::Use,
        ] {
            assert!(!reason.should_hide(true));
            assert!(reason.should_hide(false));
        }
        assert!(HideReason::Dismiss.should_hide(true));
        assert!(HideReason::Dismiss.should_hide(false));
    }

    #[test]
    fn app_switch_can_precede_resign_key_but_late_blur_cannot_close_a_refocused_panel() {
        for reason in [HideReason::AppSwitch, HideReason::OutsideClick] {
            assert!(reason.current_focus_loss(true, true));
            assert!(reason.current_focus_loss(true, false));
            assert!(!reason.current_focus_loss(false, false));
        }
        assert!(HideReason::Blur.current_focus_loss(true, false));
        assert!(!HideReason::Blur.current_focus_loss(true, true));
        assert!(!HideReason::Blur.current_focus_loss(false, false));
    }
}
