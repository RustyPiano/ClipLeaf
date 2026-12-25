#[cfg(target_os = "macos")]
use core_graphics::window::{CGWindowID, CGWindowListCopyWindowInfo, CGWindowListOption};
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use tauri::{AppHandle, Emitter, Manager};

fn record(app: &AppHandle, id: isize) {
    if !super::window_pinned() {
        return;
    }
    let state = app.state::<crate::AppState>();
    let previous = state.quickbar_foreground_window.lock().unwrap().replace(id);
    if previous == Some(id) {
        return;
    }
    if let Err(error) = app.emit_to(super::QUICKBAR_WINDOW_LABEL, "quickbar-target-changed", ()) {
        log::error!("Could not update QuickBar paste target: {error}");
    }
}

#[cfg(target_os = "macos")]
fn dismiss_on_app_switch(app: &AppHandle, pid: i32) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    let recorded = *state.quickbar_foreground_window.lock().unwrap();
    if super::TEMPORARY_HOLD.load(std::sync::atomic::Ordering::SeqCst)
        || recorded == Some(pid as isize)
    {
        return Ok(());
    }
    let window = super::get_window(app, super::QUICKBAR_WINDOW_LABEL)?;
    super::hide_quickbar_window(&window, super::HideReason::AppSwitch).map(|_| ())
}

#[cfg(target_os = "macos")]
pub(super) fn window_list(
    options: CGWindowListOption,
    id: CGWindowID,
) -> Option<Retained<NSArray<NSDictionary<NSString>>>> {
    unsafe {
        let list = CGWindowListCopyWindowInfo(options, id);
        Retained::from_raw(list.cast_mut().cast())
    }
}

#[cfg(target_os = "macos")]
pub(super) fn window_integer(window: &NSDictionary<NSString>, key: &NSString) -> Option<i32> {
    Some(
        window
            .objectForKey(key)?
            .downcast_ref::<NSNumber>()?
            .intValue(),
    )
}

#[cfg(target_os = "macos")]
fn clicked_window_pid(event: &objc2_app_kit::NSEvent) -> Option<i32> {
    use core_graphics::window::kCGWindowListOptionIncludingWindow;
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSWindow;
    use objc2_foundation::ns_string;

    let mtm = MainThreadMarker::new().expect("Expected mouse event on main thread");
    let number =
        NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(event.locationInWindow(), 0, mtm);
    if number <= 0 {
        return None;
    }
    let window =
        window_list(kCGWindowListOptionIncludingWindow, number as CGWindowID)?.firstObject()?;
    window_integer(&window, ns_string!("kCGWindowOwnerPID"))
}

#[cfg(target_os = "macos")]
pub(super) fn watch(app: &AppHandle) {
    use objc2_app_kit::{
        NSEvent, NSEventMask, NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
        NSWorkspaceDidActivateApplicationNotification,
    };
    use objc2_foundation::{NSNotification, NSOperationQueue};
    use std::ptr::NonNull;
    use std::sync::atomic::Ordering;

    let own_pid = std::process::id() as i32;
    if let Some(pid) = super::frontmost_app_pid().filter(|&pid| pid > 0 && pid != own_pid) {
        super::LAST_EXTERNAL_FOREGROUND.store(pid as isize, Ordering::Relaxed);
    }
    let handle = app.clone();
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
        if pid <= 0 || pid == own_pid || super::frontmost_app_pid() != Some(pid) {
            return;
        }
        super::LAST_EXTERNAL_FOREGROUND.store(pid as isize, Ordering::Relaxed);
        if super::window_pinned() {
            record(&handle, pid as isize);
        } else if let Err(error) = dismiss_on_app_switch(&handle, pid) {
            log::error!("Failed to dismiss QuickBar on app switch: {error}");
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

    let handle = app.clone();
    let mouse_down = block2::RcBlock::new(move |event: NonNull<NSEvent>| {
        if !super::QuickBarSession::current().open
            || super::keep_window_open()
            || super::TEMPORARY_HOLD.load(Ordering::SeqCst)
        {
            return;
        }
        let Some(pid) = clicked_window_pid(unsafe { event.as_ref() }) else {
            return;
        };
        if pid <= 0 || pid == own_pid || super::frontmost_app_pid() != Some(pid) {
            return;
        }
        if let Err(error) =
            super::get_window(&handle, super::QUICKBAR_WINDOW_LABEL).and_then(|window| {
                super::hide_quickbar_window(&window, super::HideReason::OutsideClick)
            })
        {
            log::error!("Failed to dismiss QuickBar on outside click: {error}");
        }
    });
    let mask =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    match NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &mouse_down) {
        Some(monitor) => std::mem::forget(monitor),
        None => log::error!("Failed to monitor outside clicks for QuickBar"),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn name(id: isize) -> Result<Option<String>, String> {
    use objc2_app_kit::NSRunningApplication;

    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(id as i32) else {
        return Ok(None);
    };
    app.localizedName()
        .map(|name| Some(name.to_string()))
        .ok_or_else(|| "Missing application name".into())
}

#[cfg(windows)]
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

#[cfg(windows)]
pub(super) fn watch(app: &AppHandle) -> Result<(), String> {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    use windows::Win32::UI::WindowsAndMessaging::{
        EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    APP.set(app.clone())
        .map_err(|_| "Foreground listener already installed")?;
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
        return Err("Failed to watch Windows foreground window changes".into());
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
    if hwnd.is_invalid() {
        return;
    }
    let id = hwnd.0 as isize;
    super::input::foreground_window_changed(id);
    if super::is_taskbar_window(hwnd) {
        return;
    }
    super::LAST_EXTERNAL_FOREGROUND.store(id, std::sync::atomic::Ordering::Relaxed);
    if let Some(app) = APP.get() {
        record(app, id);
    }
}

#[cfg(windows)]
const APPLICATION_FRAME_HOST: &str = "ApplicationFrameHost.exe";

#[cfg(windows)]
pub(crate) struct ProcessIdentity {
    pub(crate) path: std::path::PathBuf,
    pub(crate) name: Option<String>,
    pub(crate) executable: Option<String>,
}

#[cfg(windows)]
pub(crate) struct WindowProcess {
    pub(crate) identity: Option<ProcessIdentity>,
    pub(crate) application_frame_host: bool,
}

#[cfg(windows)]
pub(crate) fn app_name_from_path(path: &std::path::Path) -> Option<String> {
    description(path).or_else(|| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    })
}

#[cfg(windows)]
pub(crate) fn window_process_id(hwnd: windows::Win32::Foundation::HWND) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

#[cfg(windows)]
fn process_identity(pid: u32) -> Result<Option<ProcessIdentity>, String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return Ok(None);
    }
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    unsafe {
        let process =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(super::to_string)?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let closed = CloseHandle(process);
        result.map_err(super::to_string)?;
        closed.map_err(super::to_string)?;
    }
    let path = std::path::PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
    let executable = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let name = description(&path).or_else(|| executable.clone());
    Ok(Some(ProcessIdentity {
        path,
        name,
        executable,
    }))
}

#[cfg(windows)]
fn is_application_frame_host(identity: &ProcessIdentity) -> bool {
    identity
        .executable
        .as_deref()
        .is_some_and(|name| name.eq_ignore_ascii_case(APPLICATION_FRAME_HOST))
}

#[cfg(windows)]
fn child_process_identity(
    hwnd: windows::Win32::Foundation::HWND,
    parent_pid: u32,
) -> Option<ProcessIdentity> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;

    unsafe extern "system" fn collect(
        hwnd: windows::Win32::Foundation::HWND,
        lparam: windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::BOOL {
        let pids = unsafe { &mut *(lparam.0 as *mut Vec<u32>) };
        let mut pid = 0;
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid != 0 && !pids.contains(&pid) {
            pids.push(pid);
        }
        windows::Win32::Foundation::BOOL(1)
    }

    let mut pids = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            hwnd,
            Some(collect),
            LPARAM(&mut pids as *mut Vec<u32> as isize),
        );
    }
    for pid in pids.into_iter().filter(|pid| *pid != parent_pid) {
        match process_identity(pid) {
            Ok(Some(identity)) if !is_application_frame_host(&identity) => return Some(identity),
            Ok(_) => {}
            Err(error) => log::debug!("Could not read application path: {error}"),
        }
    }
    None
}

#[cfg(windows)]
pub(crate) fn window_process(
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<WindowProcess, String> {
    let pid = window_process_id(hwnd);
    if pid == 0 {
        return Ok(WindowProcess {
            identity: None,
            application_frame_host: false,
        });
    }
    let Some(identity) = process_identity(pid)? else {
        return Ok(WindowProcess {
            identity: None,
            application_frame_host: false,
        });
    };
    if !is_application_frame_host(&identity) {
        return Ok(WindowProcess {
            identity: Some(identity),
            application_frame_host: false,
        });
    }
    Ok(WindowProcess {
        identity: child_process_identity(hwnd, pid),
        application_frame_host: true,
    })
}

#[cfg(windows)]
pub(super) fn name(id: isize) -> Result<Option<String>, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;

    let hwnd = HWND(id as *mut _);
    let process = window_process(hwnd)?;
    if let Some(name) = process.identity.and_then(|identity| identity.name) {
        return Ok(Some(name));
    }
    if process.application_frame_host {
        let mut title = [0u16; 256];
        let length = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
        return Ok((length > 0).then(|| String::from_utf16_lossy(&title[..length])));
    }
    Ok(None)
}

#[cfg(windows)]
fn description(path: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    let path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let path = PCWSTR(path.as_ptr());
    let size = unsafe { GetFileVersionInfoSizeW(path, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u16; (size as usize).div_ceil(2)];
    unsafe { GetFileVersionInfoW(path, 0, size, data.as_mut_ptr().cast()) }.ok()?;
    let query = |key: &str, bytes: bool| {
        let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
        let mut value = std::ptr::null_mut();
        let mut length = 0;
        let found = unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                PCWSTR(key.as_ptr()),
                &mut value,
                &mut length,
            )
        };
        if !found.as_bool() || value.is_null() {
            return None;
        }
        let offset = (value as usize).checked_sub(data.as_ptr() as usize)? / 2;
        let count = if bytes { length / 2 } else { length };
        data.get(offset..offset.checked_add(count as usize)?)
    };
    let translations = query(r"\VarFileInfo\Translation", true)?;
    translations.chunks_exact(2).find_map(|entry| {
        let key = format!(
            r"\StringFileInfo\{:04x}{:04x}\FileDescription",
            entry[0], entry[1]
        );
        let text = String::from_utf16_lossy(query(&key, false)?);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_owned())
    })
}
