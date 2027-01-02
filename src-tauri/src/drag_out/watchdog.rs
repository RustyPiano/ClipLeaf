use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
            VK_XBUTTON1, VK_XBUTTON2,
        },
        WindowsAndMessaging::{
            GetClassNameW, GetGUIThreadInfo, GetSystemMetrics, GetWindowThreadProcessId,
            PostMessageW, GUITHREADINFO, SM_SWAPBUTTON, WM_KEYDOWN, WM_KEYUP,
        },
    },
};

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

pub(crate) fn left_pressed() -> bool {
    held(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } == 0 {
        VK_LBUTTON
    } else {
        VK_RBUTTON
    })
}

fn stuck_capture(thread: u32) -> windows::core::Result<Option<HWND>> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info)? };
    let window = info.hwndCapture;
    if window.0.is_null()
        || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
            .into_iter()
            .any(held)
        || unsafe { GetWindowThreadProcessId(window, None) } != thread
    {
        return Ok(None);
    }
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(window, &mut name) };
    let class = String::from_utf16_lossy(&name[..len as usize]);
    Ok((class == "CLIPBRDWNDCLASS").then_some(window))
}

fn watch(thread: u32, done: Receiver<()>) -> windows::core::Result<()> {
    let mut suspect = None;
    while let Err(RecvTimeoutError::Timeout) = done.recv_timeout(Duration::from_millis(100)) {
        let Some(window) = stuck_capture(thread)? else {
            suspect = None;
            continue;
        };
        let (previous, since) = *suspect.get_or_insert((window, Instant::now()));
        if previous != window {
            suspect = Some((window, Instant::now()));
        } else if since.elapsed() >= Duration::from_secs(5) {
            if stuck_capture(thread)? != Some(window) || done.try_recv() != Err(TryRecvError::Empty)
            {
                suspect = None;
                continue;
            }
            let key = WPARAM(VK_ESCAPE.0 as usize);
            unsafe {
                PostMessageW(window, WM_KEYDOWN, key, LPARAM(0x00010001))?;
                PostMessageW(window, WM_KEYUP, key, LPARAM(0xc0010001u32 as isize))?;
            }
            log::warn!("Posted Escape to stalled Windows drag");
            break;
        }
    }
    Ok(())
}

pub(crate) fn start() -> Result<Sender<()>, String> {
    let thread = unsafe { GetCurrentThreadId() };
    let (stop, done) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            if let Err(error) = watch(thread, done) {
                log::error!("Drag watchdog failed: {error}");
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(stop)
}
