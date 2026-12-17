use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use tauri::{AppHandle, WebviewWindow};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, PostMessageW, WM_KEYDOWN, WM_KEYUP,
};

use crate::{focus, input, report, DRAG_ICON, SAMPLES, SAMPLE_IMAGE};

fn stuck_capture(thread: u32) -> Result<Option<isize>> {
    let capture = focus::thread_info(thread)?.hwndCapture;
    if capture.0.is_null()
        || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
            .into_iter()
            .any(input::held)
        || unsafe { GetWindowThreadProcessId(capture, None) } != thread
        || focus::class(capture.0 as isize) != "CLIPBRDWNDCLASS"
    {
        return Ok(None);
    }
    Ok(Some(capture.0 as isize))
}

fn watch(thread: u32, done: Receiver<()>) -> Result<bool> {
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
            if stuck_capture(thread)? != Some(window) || !input::DRAGGING.load(SeqCst) {
                suspect = None;
                continue;
            }
            let key = WPARAM(VK_ESCAPE.0 as usize);
            unsafe {
                PostMessageW(focus::hwnd(window), WM_KEYDOWN, key, LPARAM(0x00010001))?;
                PostMessageW(
                    focus::hwnd(window),
                    WM_KEYUP,
                    key,
                    LPARAM(0xc0010001u32 as isize),
                )?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn run(app: &AppHandle, window: WebviewWindow, kind: &str) -> Result<()> {
    let (name, bytes) = match kind {
        "image" => ("示例图片.png", SAMPLE_IMAGE),
        "text" => ("示例文字.txt", SAMPLES[0].as_bytes()),
        _ => bail!("未知文件类型"),
    };
    let folder = std::env::temp_dir().join("clipleaf-probe");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(name);
    std::fs::write(&path, bytes)?;
    let source = if window.label() == "main" {
        "主窗口"
    } else {
        "小窗口"
    };
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if !input::held(VK_LBUTTON) {
            return report(&handle, "拖出文件", Some(false), "开始拖动前鼠标已松开");
        }
        if input::DRAGGING.swap(true, SeqCst) {
            return report(&handle, "拖出文件", Some(false), "已有拖动操作");
        }
        let thread = unsafe { GetCurrentThreadId() };
        let logger = handle.clone();
        let (stop, done) = channel();
        std::thread::spawn(move || match watch(thread, done) {
            Ok(true) => report(
                &logger,
                "拖动看护",
                Some(false),
                "鼠标松开后 CLIPBRDWNDCLASS 仍捕获 5 秒，已投递 Esc",
            ),
            Ok(false) => {}
            Err(error) => report(&logger, "拖动看护", Some(false), format!("{error:#}")),
        });
        let before = focus::current();
        let started = Instant::now();
        let (send, receive) = channel();
        let result = drag::start_drag(
            &window,
            drag::DragItem::Files(vec![path]),
            drag::Image::Raw(DRAG_ICON.to_vec()),
            move |result, _| send.send(result).expect("无法记录拖动结果"),
            drag::Options::default(),
        );
        input::DRAGGING.store(false, SeqCst);
        drop(stop);
        let outcome = match result {
            Err(error) => return report(&handle, "拖出文件", Some(false), error.to_string()),
            Ok(()) => match receive.try_recv() {
                Ok(drag::DragResult::Dropped) => "系统报告已放下",
                Ok(drag::DragResult::Cancel) => "取消或未放下",
                Err(error) => return report(&handle, "拖出文件", Some(false), error.to_string()),
            },
        };
        report(
            &handle,
            "拖出文件",
            None,
            format!(
                "{source}，{name}，{outcome}，{} ms，{} → {}",
                started.elapsed().as_millis(),
                before.describe(),
                focus::current().describe()
            ),
        );
    })?;
    Ok(())
}

#[tauri::command(async)]
pub fn start_drag(app: AppHandle, window: WebviewWindow, kind: String) {
    if let Err(error) = run(&app, window, &kind) {
        report(&app, "拖出文件", Some(false), format!("{error:#}"));
    }
}
