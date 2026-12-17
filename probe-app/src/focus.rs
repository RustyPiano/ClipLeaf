use std::mem::size_of;
use std::sync::atomic::Ordering::SeqCst;

use anyhow::{ensure, Context, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, VK_LBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::input;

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

fn activate_attached(window: isize) -> Result<()> {
    let front = foreground();
    ensure!(front != 0, "没有当前前台窗口");
    let current = unsafe { GetCurrentThreadId() };
    let other = unsafe { GetWindowThreadProcessId(hwnd(front), None) };
    ensure!(other != 0, "无法获取前台窗口线程");
    ensure!(current != other, "前台窗口属于当前线程，无法连接自身");
    unsafe {
        AttachThreadInput(current, other, true)
            .ok()
            .context("连接前台线程失败")?;
        let _ = SetForegroundWindow(hwnd(window));
        let detached = AttachThreadInput(current, other, false).ok();
        let activated = foreground() == window;
        detached.context("解除前台线程连接失败")?;
        ensure!(activated, "连接后仍未取得前台");
    }
    Ok(())
}

pub fn activate(window: isize) -> Result<&'static str> {
    ensure!(window != 0, "目标窗口无效");
    if foreground() == window {
        return Ok("目标窗口已在前台");
    }
    let attempt = || {
        unsafe {
            let _ = SetForegroundWindow(hwnd(window));
        }
        foreground() == window
    };
    if attempt() {
        return Ok("直接调用 SetForegroundWindow");
    }
    let mouse_result = if input::DRAGGING.load(SeqCst) || input::held(VK_LBUTTON) {
        "拖动中或左键按住，跳过零位移鼠标输入"
    } else {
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
        let sent = unsafe { SendInput(&[mouse], size_of::<INPUT>() as i32) } == 1;
        if attempt() {
            return Ok(if sent {
                "SendInput 零位移鼠标输入后调用 SetForegroundWindow"
            } else {
                "SendInput 未送达，重试 SetForegroundWindow 成功"
            });
        }
        if sent {
            "零位移鼠标输入后仍失败"
        } else {
            "SendInput 未送达，重试失败"
        }
    };
    activate_attached(window).with_context(|| format!(
        "三种方式均未完成前台切换，直接调用 SetForegroundWindow 失败，{mouse_result}，AttachThreadInput 未完成"
    ))?;
    Ok("AttachThreadInput 连接前台线程后调用 SetForegroundWindow")
}

pub fn hide(panel: isize, target: isize) -> Result<&'static str> {
    let front = foreground();
    let restore = if front == panel {
        activate(target)
    } else if front == target {
        Ok("原窗口已在前台，无需恢复")
    } else {
        Ok("已切换到其他窗口，未恢复原窗口")
    };
    unsafe {
        let _ = ShowWindow(hwnd(panel), SW_HIDE);
    }
    no_activate(panel, true)?;
    restore
}
