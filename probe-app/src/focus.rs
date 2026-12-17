use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(window: &tauri::WebviewWindow) -> HWND {
    HWND(window.hwnd().expect("window handle").0)
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn focused_control(window: isize) -> isize {
    unsafe {
        let thread = GetWindowThreadProcessId(HWND(window as *mut _), None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let _ = GetGUIThreadInfo(thread, &mut info);
        info.hwndFocus.0 as isize
    }
}

pub fn class_and_title(window: isize) -> String {
    let window = HWND(window as *mut _);
    let mut class = [0u16; 128];
    let mut title = [0u16; 128];
    unsafe {
        let class_length = GetClassNameW(window, &mut class).max(0) as usize;
        let title_length = GetWindowTextW(window, &mut title).max(0) as usize;
        format!(
            "{} / {}",
            String::from_utf16_lossy(&class[..class_length]),
            String::from_utf16_lossy(&title[..title_length])
                .chars()
                .take(24)
                .collect::<String>()
        )
    }
}

pub fn never_activate(window: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let wanted = style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize;
        SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
    }
}

pub fn show_without_focus(window: HWND) {
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            window,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn hide(window: HWND) {
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

pub fn bring_to_front(window: HWND) -> &'static str {
    unsafe {
        if SetForegroundWindow(window).as_bool() && GetForegroundWindow() == window {
            return "直接取得焦点";
        }
        let other = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let current = GetCurrentThreadId();
        let _ = AttachThreadInput(current, other, true);
        let _ = SetForegroundWindow(window);
        let _ = AttachThreadInput(current, other, false);
        if GetForegroundWindow() == window {
            "合并输入线程后取得焦点"
        } else {
            "没有取得焦点"
        }
    }
}
