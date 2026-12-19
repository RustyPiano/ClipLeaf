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
pub(super) fn watch(app: &AppHandle) {
    use objc2_app_kit::{
        NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
        NSWorkspaceDidActivateApplicationNotification,
    };
    use objc2_foundation::NSNotification;
    use std::ptr::NonNull;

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
        if pid > 0 && pid != std::process::id() as i32 {
            record(&handle, pid as isize);
        }
    });
    unsafe {
        let _observer = NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &callback,
            );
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
pub(super) fn name(id: isize) -> Result<Option<String>, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, GetWindowThreadProcessId};

    let hwnd = HWND(id as *mut _);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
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
        CloseHandle(process).map_err(super::to_string)?;
        result.map_err(super::to_string)?;
    }
    let full_path = String::from_utf16_lossy(&path[..length as usize]);
    let file_name = std::path::Path::new(&full_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    if file_name.as_deref() == Some("ApplicationFrameHost.exe") {
        let mut title = [0u16; 256];
        let length = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
        return Ok((length > 0).then(|| String::from_utf16_lossy(&title[..length])));
    }
    Ok(description(PCWSTR(path.as_ptr())).or(file_name))
}

#[cfg(windows)]
fn description(path: windows::core::PCWSTR) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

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
