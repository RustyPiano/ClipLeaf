use std::mem::size_of;

use anyhow::{ensure, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub window: isize,
    pub control: isize,
}

pub fn hwnd(value: isize) -> HWND {
    HWND(value as *mut _)
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn thread_info(thread: u32) -> windows::core::Result<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info)? };
    Ok(info)
}

pub fn current() -> Focus {
    let window = foreground();
    let control = match thread_info(0) {
        Ok(info) if info.hwndActive.0 as isize == window => info.hwndFocus.0 as isize,
        _ => 0,
    };
    Focus { window, control }
}

impl Focus {
    pub fn is_child_of(self, panel: isize) -> bool {
        self.window == panel
            && self.control != 0
            && unsafe { IsChild(hwnd(panel), hwnd(self.control)).as_bool() }
    }

    pub fn describe(self) -> String {
        format!(
            "{} ({:#x}) / {} ({:#x})",
            class(self.window),
            self.window,
            class(self.control),
            self.control
        )
    }
}

pub fn class(window: isize) -> String {
    if window == 0 {
        return "未知".into();
    }
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd(window), &mut name) };
    String::from_utf16_lossy(&name[..length as usize])
}

pub fn no_activate(panel: isize, enabled: bool) -> Result<()> {
    unsafe {
        let window = hwnd(panel);
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize;
        let flag = WS_EX_NOACTIVATE.0 as isize;
        let wanted = if enabled { style | flag } else { style & !flag };
        SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
        ensure!(
            GetWindowLongPtrW(window, GWL_EXSTYLE) == wanted,
            "无法设置小窗口激活方式"
        );
    }
    Ok(())
}

pub fn show(panel: isize) -> Result<()> {
    no_activate(panel, true)?;
    unsafe {
        SetWindowPos(
            hwnd(panel),
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )?;
    }
    Ok(())
}

pub fn activate(window: isize) -> Result<()> {
    ensure!(
        foreground() == window || unsafe { SetForegroundWindow(hwnd(window)).as_bool() },
        "系统拒绝切换前台窗口"
    );
    Ok(())
}

pub fn hide(panel: isize, target: isize) -> Result<()> {
    let restore = if foreground() == panel {
        activate(target)
    } else {
        Ok(())
    };
    unsafe {
        let _ = ShowWindow(hwnd(panel), SW_HIDE);
    }
    no_activate(panel, true)?;
    restore
}
