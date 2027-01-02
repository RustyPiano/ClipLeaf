use std::ffi::c_void;
use std::mem::size_of;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW, GetWindowThreadProcessId, IsChild,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, GUITHREADINFO, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub fn hwnd(value: isize) -> HWND {
    HWND(value as *mut c_void)
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

fn elevated_process(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = HANDLE::default();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
            let _ = CloseHandle(process);
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut length = 0;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
        result.is_err() || elevation.TokenIsElevated != 0
    }
}

pub fn can_open_without_focus(foreground: isize, panel: isize) -> bool {
    if foreground == 0 || foreground == panel {
        return false;
    }
    let window = hwnd(foreground);
    if super::is_taskbar_window(window) {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid != 0 && pid != std::process::id() && !elevated_process(pid)
}

pub fn no_activate(panel: isize, enabled: bool) -> Result<(), String> {
    unsafe {
        let window = hwnd(panel);
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize;
        let flag = WS_EX_NOACTIVATE.0 as isize;
        let wanted = if enabled { style | flag } else { style & !flag };
        SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
        if GetWindowLongPtrW(window, GWL_EXSTYLE) != wanted {
            return Err("Could not update QuickBar activation style".into());
        }
    }
    Ok(())
}

pub fn set_visible_no_activate(panel: isize, visible: bool) -> Result<(), String> {
    let flags = if visible {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW | SWP_NOZORDER
    };
    unsafe {
        SetWindowPos(
            hwnd(panel),
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | flags,
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn panel_has_focus(panel: isize) -> bool {
    if foreground() != panel {
        return false;
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetGUIThreadInfo(0, &mut info).is_err() {
            return false;
        }
        info.hwndActive.0 as isize == panel
            && info.hwndFocus.0 as isize != 0
            && IsChild(hwnd(panel), info.hwndFocus).as_bool()
    }
}

fn wait_for_foreground(expected: isize, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let current = foreground();
        if current == expected {
            return true;
        }
        if current != 0 || Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn wait_for_nonzero_foreground(timeout: Duration) -> Option<isize> {
    let deadline = Instant::now() + timeout;
    loop {
        let current = foreground();
        if current != 0 {
            return Some(current);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn activate_attached(window: isize) -> Result<(), String> {
    let front =
        wait_for_nonzero_foreground(Duration::from_millis(50)).ok_or("No foreground window")?;
    let current = unsafe { GetCurrentThreadId() };
    let other = unsafe { GetWindowThreadProcessId(hwnd(front), None) };
    if other == 0 || other == current {
        return Err("Could not attach to the foreground thread".into());
    }
    unsafe {
        if !AttachThreadInput(current, other, true).as_bool() {
            return Err("Could not attach to the foreground thread".into());
        }
        let _ = SetForegroundWindow(hwnd(window));
        let activated = wait_for_foreground(window, Duration::from_millis(80));
        let detached = AttachThreadInput(current, other, false);
        if !detached.as_bool() {
            return Err("Could not detach from the foreground thread".into());
        }
        if !activated {
            return Err("Could not bring QuickBar to the foreground".into());
        }
    }
    Ok(())
}

pub fn activate(window: isize) -> Result<(), String> {
    if window == 0 {
        return Err("Invalid QuickBar window".into());
    }
    if foreground() == window {
        return Ok(());
    }
    let attempt = || {
        unsafe {
            let _ = SetForegroundWindow(hwnd(window));
        }
        wait_for_foreground(window, Duration::from_millis(80))
    };
    if attempt() {
        return Ok(());
    }
    let mouse = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                ..Default::default()
            },
        },
    };
    let _ = unsafe { SendInput(&[mouse], size_of::<INPUT>() as i32) };
    if attempt() {
        return Ok(());
    }
    activate_attached(window)
}
