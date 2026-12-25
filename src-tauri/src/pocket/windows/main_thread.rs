use std::sync::atomic::{AtomicIsize, Ordering};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, PostMessageW, RegisterClassW, HWND_MESSAGE,
            WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
        },
    },
};

type Action = Box<dyn FnOnce() + Send>;

static WINDOW: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn handle(
    window: HWND,
    message: u32,
    first: WPARAM,
    second: LPARAM,
) -> LRESULT {
    if message == WM_APP {
        let action = unsafe { Box::from_raw(second.0 as *mut Action) };
        action();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, first, second) }
}

pub fn prepare() -> windows::core::Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: module.into(),
            lpszClassName: w!("ClipLeafPocket"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("ClipLeafPocket"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            module,
            None,
        )?;
        WINDOW.store(window.0 as isize, Ordering::SeqCst);
    }
    Ok(())
}

pub fn run(action: impl FnOnce() + Send + 'static) {
    let window = HWND(WINDOW.load(Ordering::SeqCst) as *mut _);
    if window.is_invalid() {
        log::error!("Pocket main thread is not ready");
        return;
    }
    let action: *mut Action = Box::into_raw(Box::new(Box::new(action)));
    if let Err(error) = unsafe { PostMessageW(window, WM_APP, WPARAM(0), LPARAM(action as isize)) }
    {
        drop(unsafe { Box::from_raw(action) });
        log::error!("Pocket main thread: {error}");
    }
}

pub fn run_after(milliseconds: u64, action: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(milliseconds));
        run(action);
    });
}
