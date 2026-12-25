use crate::pocket::shake::ShakeDetector;
use std::{
    cell::RefCell,
    mem::size_of,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST},
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        HiDpi::{
            GetDpiForMonitor, SetThreadDpiAwarenessContext,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
        },
        WindowsAndMessaging::{
            DispatchMessageW, GetClassNameW, GetCursorPos, GetGUIThreadInfo, GetMessageW,
            KillTimer, PostThreadMessageW, SetTimer, EVENT_SYSTEM_CAPTURESTART, GUITHREADINFO, MSG,
            WINEVENT_OUTOFCONTEXT, WM_QUIT, WM_TIMER,
        },
    },
};

const DRAG_WINDOW: &str = "CLIPBRDWNDCLASS";
const SAMPLE_MS: u32 = 10;

pub static OWN_DRAG: AtomicBool = AtomicBool::new(false);

pub enum Signal {
    Started,
    Shaken(POINT),
    Ended,
}

struct Tracked {
    window: isize,
    thread: u32,
    timer: usize,
    since: Instant,
    detector: ShakeDetector,
}

type Listener = Box<dyn Fn(Signal)>;

thread_local! {
    static DRAG: RefCell<Option<Tracked>> = const { RefCell::new(None) };
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

fn notify(signal: Signal) {
    LISTENER.with_borrow(|listener| {
        if let Some(listener) = listener {
            listener(signal);
        }
    });
}

pub fn scale_at(point: POINT) -> f64 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_err() {
            return 1.0;
        }
    }
    f64::from(x) / 96.0
}

unsafe extern "system" fn captured(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    thread: u32,
    _time: u32,
) {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    if OWN_DRAG.load(Ordering::SeqCst) || String::from_utf16_lossy(&name[..length]) != DRAG_WINDOW {
        return;
    }
    let started = DRAG.with_borrow_mut(|drag| {
        if drag.is_some() {
            return false;
        }
        *drag = Some(Tracked {
            window: window.0 as isize,
            thread,
            timer: unsafe { SetTimer(None, 0, SAMPLE_MS, None) },
            since: Instant::now(),
            detector: ShakeDetector::default(),
        });
        true
    });
    if started {
        notify(Signal::Started);
    }
}

fn holds_capture(thread: u32, window: isize) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info) }.is_ok() && info.hwndCapture.0 as isize == window
}

fn sample() {
    let signal = DRAG.with_borrow_mut(|drag| {
        let tracked = drag.as_mut()?;
        if !holds_capture(tracked.thread, tracked.window) {
            let _ = unsafe { KillTimer(None, tracked.timer) };
            *drag = None;
            return Some(Signal::Ended);
        }
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point) }.ok()?;
        let scale = scale_at(point);
        tracked
            .detector
            .feed(
                (f64::from(point.x) / scale, f64::from(point.y) / scale),
                tracked.since.elapsed().as_secs_f64(),
            )
            .then_some(Signal::Shaken(point))
    });
    if let Some(signal) = signal {
        notify(signal);
    }
}

pub struct Watcher(u32);

impl Watcher {
    pub fn start(listener: impl Fn(Signal) + Send + 'static) -> Result<Self, String> {
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("pocket-drag".into())
            .spawn(move || unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                LISTENER.set(Some(Box::new(listener)));
                let hook = SetWinEventHook(
                    EVENT_SYSTEM_CAPTURESTART,
                    EVENT_SYSTEM_CAPTURESTART,
                    None,
                    Some(captured),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if hook.is_invalid() {
                    let _ = ready.send(Err("Could not watch for drags".to_string()));
                    return;
                }
                let _ = ready.send(Ok(GetCurrentThreadId()));
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    if message.message == WM_TIMER {
                        sample();
                    } else {
                        DispatchMessageW(&message);
                    }
                }
                let _ = UnhookWinEvent(hook);
            })
            .map_err(|e| e.to_string())?;
        started.recv().map_err(|e| e.to_string())?.map(Self)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Err(error) = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) } {
            log::warn!("Stop Pocket drag watcher: {error}");
        }
    }
}
