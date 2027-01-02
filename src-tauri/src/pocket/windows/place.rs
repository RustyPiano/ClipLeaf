use super::watcher::scale_at;
use crate::{drag_out::watchdog::left_pressed, pocket::view::PocketRect};
use std::{
    mem::size_of,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{BOOL, HWND, POINT, RECT},
    Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn,
        MONITORINFO, MONITOR_DEFAULTTONEAREST, RGN_OR,
    },
    UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, SystemParametersInfoW, GWL_EXSTYLE, HWND_TOPMOST, SPI_GETCLIENTAREAANIMATION,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    },
};

pub const WIDTH: f64 = 428.0;
pub const HEIGHT: f64 = 736.0;
pub const SIDE: f64 = 180.0;
pub const HOME: PocketRect = PocketRect {
    x: 124.0,
    y: 278.0,
    width: SIDE,
    height: SIDE,
};
pub const EDGE: f64 = 12.0;
const GAP: f64 = 64.0;
const SHADOW: f64 = 24.0;
const PHONE_ROOM: f64 = 64.0;
const GLIDE: Duration = Duration::from_millis(280);
const FRAME: Duration = Duration::from_millis(8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub area: PocketRect,
    pub scale: f64,
}

impl Screen {
    pub fn at(point: POINT) -> Self {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = unsafe {
            GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info)
        };
        let scale = scale_at(point) * text_scale();
        let work = info.rcWork;
        Self {
            area: PocketRect {
                x: f64::from(work.left) / scale,
                y: f64::from(work.top) / scale,
                width: f64::from(work.right - work.left) / scale,
                height: f64::from(work.bottom - work.top) / scale,
            },
            scale,
        }
    }
}

fn text_scale() -> f64 {
    let percent = winreg::HKCU
        .open_subkey("Software\\Microsoft\\Accessibility")
        .and_then(|key| key.get_value::<u32, _>("TextScaleFactor"))
        .unwrap_or(100);
    f64::from(percent.clamp(100, 225)) / 100.0
}

pub fn cursor() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

pub fn contains(rect: &PocketRect, x: f64, y: f64) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

pub fn beside(point: (f64, f64), size: (f64, f64), area: &PocketRect, phone: bool) -> (f64, f64) {
    let below = if phone { PHONE_ROOM } else { 0.0 };
    let x = if point.0 > area.x + area.width / 2.0 {
        point.0 - GAP - size.0
    } else {
        point.0 + GAP
    };
    let right = area.x + area.width - EDGE - size.0;
    let bottom = area.y + area.height - EDGE - below - size.1;
    (
        x.max(area.x + EDGE).min(right),
        (point.1 - size.1 / 2.0).max(area.y + EDGE).min(bottom),
    )
}

fn hwnd(window: isize) -> HWND {
    HWND(window as *mut _)
}

pub fn origin(window: isize) -> POINT {
    let mut rect = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd(window), &mut rect) };
    POINT {
        x: rect.left,
        y: rect.top,
    }
}

pub fn local(window: isize, scale: f64, point: POINT) -> (f64, f64) {
    let origin = origin(window);
    (
        f64::from(point.x - origin.x) / scale,
        f64::from(point.y - origin.y) / scale,
    )
}

pub fn show(window: isize, at: POINT, scale: f64) {
    let size = |value: f64| (value * scale).round() as i32;
    for _ in 0..2 {
        if let Err(error) = unsafe {
            SetWindowPos(
                hwnd(window),
                HWND_TOPMOST,
                at.x,
                at.y,
                size(WIDTH),
                size(HEIGHT),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        } {
            log::warn!("Show Pocket: {error}");
        }
    }
}

pub fn float(window: isize) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd(window), GWL_EXSTYLE);
        let style = style & !(WS_EX_APPWINDOW.0 as isize) | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(hwnd(window), GWL_EXSTYLE, style);
    }
}

pub fn hide(window: isize) {
    let _ = unsafe { ShowWindow(hwnd(window), SW_HIDE) };
}

pub fn shape(window: isize, scale: f64, rects: &[PocketRect]) {
    let edge = |value: f64| (value * scale).round() as i32;
    unsafe {
        let whole = CreateRectRgn(0, 0, 0, 0);
        for rect in rects {
            let part = CreateRectRgn(
                edge(rect.x - SHADOW),
                edge(rect.y - SHADOW),
                edge(rect.x + rect.width + SHADOW),
                edge(rect.y + rect.height + SHADOW),
            );
            CombineRgn(whole, whole, part, RGN_OR);
            let _ = DeleteObject(part);
        }
        if SetWindowRgn(hwnd(window), whole, true) == 0 {
            let _ = DeleteObject(whole);
        }
    }
}

fn shift(window: isize, at: POINT) {
    let _ = unsafe {
        SetWindowPos(
            hwnd(window),
            None,
            at.x,
            at.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    };
}

fn animated() -> bool {
    let mut on = BOOL(1);
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    result.is_err() || on.as_bool()
}

pub fn glide(window: isize, to: POINT) {
    if !animated() {
        return shift(window, to);
    }
    let from = origin(window);
    let start = Instant::now();
    loop {
        let part = (start.elapsed().as_secs_f64() / GLIDE.as_secs_f64()).min(1.0);
        let eased = 1.0 - (1.0 - part).powi(3);
        let step = |from: i32, to: i32| from + (f64::from(to - from) * eased).round() as i32;
        shift(
            window,
            POINT {
                x: step(from.x, to.x),
                y: step(from.y, to.y),
            },
        );
        if part >= 1.0 {
            return;
        }
        std::thread::sleep(FRAME);
    }
}

pub fn follow_pointer(window: isize) {
    let (from, start) = (origin(window), cursor());
    while left_pressed() {
        let now = cursor();
        shift(
            window,
            POINT {
                x: from.x + now.x - start.x,
                y: from.y + now.y - start.y,
            },
        );
        std::thread::sleep(FRAME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pocket_opens_beside_the_pointer_and_on_screen() {
        let area = PocketRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1040.0,
        };
        let size = (SIDE, SIDE);
        assert_eq!(beside((400.0, 500.0), size, &area, false), (464.0, 410.0));
        assert_eq!(beside((1500.0, 500.0), size, &area, false), (1256.0, 410.0));
        assert_eq!(beside((5.0, 1039.0), size, &area, false), (69.0, 848.0));
        assert_eq!(beside((5.0, 1039.0), size, &area, true), (69.0, 784.0));
        assert_eq!(beside((1900.0, 0.0), size, &area, false).1, 12.0);
    }
}
