#![cfg_attr(windows, windows_subsystem = "windows")]

mod focus;
mod input;
#[path = "../../probe-cli/src/net.rs"]
mod net;
mod ocr;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use input::{Signal, PANEL_FOCUSED, PANEL_OPEN, WIN_V_ENABLED};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const SAMPLES: [&str; 4] = [
    "周四下午三点改到 402 会议室。",
    "https://clipleaf.app/",
    "王小明",
    "20260001",
];
const SAMPLE_IMAGE: &[u8] = include_bytes!("../sample.png");
const DRAG_ICON: &[u8] = include_bytes!("../icons/32x32.png");

static TARGET: AtomicIsize = AtomicIsize::new(0);
static SEARCH_READY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize)]
struct Report {
    test: String,
    ok: Option<bool>,
    detail: String,
}

fn report(app: &AppHandle, test: &str, ok: Option<bool>, detail: impl Into<String>) {
    let _ = app.emit_to(
        "main",
        "report",
        Report {
            test: test.into(),
            ok,
            detail: detail.into(),
        },
    );
}

fn panel(app: &AppHandle) -> WebviewWindow {
    app.get_webview_window("panel").expect("panel window")
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle) -> T + Send + 'static,
) -> T {
    let (send, receive) = channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = send.send(work(&handle));
    })
    .expect("main thread");
    receive.recv().expect("main thread result")
}

fn handle_signals(app: AppHandle, signals: Receiver<Signal>) {
    for signal in signals {
        match signal {
            Signal::Toggle if PANEL_OPEN.load(SeqCst) => close_panel(&app, true),
            Signal::Toggle => open_panel(&app),
            Signal::Typing => take_focus(&app),
            Signal::Move(step) => drop(app.emit_to("panel", "move", step)),
            Signal::Enter => drop(app.emit_to("panel", "enter", ())),
            Signal::Escape => close_panel(&app, true),
            Signal::Pick(index) => use_sample(&app, index, "Ctrl+数字"),
        }
    }
}

fn open_panel(app: &AppHandle) {
    let started = Instant::now();
    let target = focus::foreground();
    let control = focus::focused_control(target);
    TARGET.store(target, SeqCst);
    PANEL_FOCUSED.store(false, SeqCst);
    input::forget_typing();
    let _ = app.emit_to("panel", "reset", ());
    on_main(app, |app| {
        focus::show_without_focus(focus::hwnd(&panel(app)))
    });
    PANEL_OPEN.store(true, SeqCst);
    let shown = started.elapsed().as_millis();
    std::thread::sleep(Duration::from_millis(150));
    let kept = focus::foreground() == target && focus::focused_control(target) == control;
    report(
        app,
        "打开不抢焦点",
        Some(kept),
        format!(
            "{}，{shown} ms 打开，打开后前台为 {}",
            focus::class_and_title(target),
            focus::class_and_title(focus::foreground())
        ),
    );
}

fn close_panel(app: &AppHandle, restore: bool) {
    let had_focus = PANEL_FOCUSED.swap(false, SeqCst);
    PANEL_OPEN.store(false, SeqCst);
    input::forget_typing();
    on_main(app, move |app| {
        let window = focus::hwnd(&panel(app));
        if restore && had_focus {
            focus::bring_to_front(windows::Win32::Foundation::HWND(
                TARGET.load(SeqCst) as *mut _
            ));
        }
        focus::hide(window);
    });
}

fn take_focus(app: &AppHandle) {
    let started = Instant::now();
    SEARCH_READY.store(false, SeqCst);
    let way = on_main(app, |app| {
        let panel = panel(app);
        let way = focus::bring_to_front(focus::hwnd(&panel));
        let _ = panel.set_focus();
        let _ = panel.eval("focusSearch()");
        way
    });
    while !SEARCH_READY.load(SeqCst) && started.elapsed() < Duration::from_millis(800) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let ready = SEARCH_READY.load(SeqCst);
    let waited = started.elapsed().as_millis();
    let typed = input::replay_typing();
    let _ = app.emit_to("panel", "replayed", typed.clone());
    report(
        app,
        "输入时取得焦点",
        Some(ready),
        format!("{way}，{waited} ms，补发按键 {typed:?}"),
    );
}

fn use_sample(app: &AppHandle, index: usize, way: &str) {
    let Some(text) = SAMPLES.get(index) else {
        return;
    };
    let target = TARGET.load(SeqCst);
    close_panel(app, true);
    let written = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(*text));
    let deadline = Instant::now() + Duration::from_millis(500);
    while focus::foreground() != target && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let returned = focus::foreground() == target;
    if returned {
        input::send_paste();
    }
    report(
        app,
        "粘贴回原窗口",
        Some(returned && written.is_ok()),
        format!("{way} 粘贴“{text}”到 {}", focus::class_and_title(target)),
    );
}

#[tauri::command(async)]
fn pick(app: AppHandle, index: usize, way: String) {
    use_sample(&app, index, &way);
}

#[tauri::command(async)]
fn cancel(app: AppHandle) {
    close_panel(&app, true);
}

#[tauri::command]
fn search_focused() {
    SEARCH_READY.store(true, SeqCst);
}

#[tauri::command]
fn note(app: AppHandle, test: String, ok: Option<bool>, detail: String) {
    report(&app, &test, ok, detail);
}

#[tauri::command]
fn set_win_v(enabled: bool) {
    WIN_V_ENABLED.store(enabled, SeqCst);
}

#[tauri::command(async)]
fn recognize(app: AppHandle, from_clipboard: bool) {
    let result = (|| {
        let (pixels, width, height) = if from_clipboard {
            let image = arboard::Clipboard::new()?.get_image()?;
            (
                image.bytes.into_owned(),
                image.width as u32,
                image.height as u32,
            )
        } else {
            let image = image::load_from_memory(SAMPLE_IMAGE)?.into_rgba8();
            let (width, height) = image.dimensions();
            (image.into_raw(), width, height)
        };
        ocr::recognize(&pixels, width, height)
    })();
    match result {
        Ok(text) => report(&app, "图片文字识别", Some(text.contains("行")), text),
        Err(error) => report(&app, "图片文字识别", Some(false), format!("{error:#}")),
    }
}

fn drag_file(kind: &str) -> std::io::Result<PathBuf> {
    let folder = std::env::temp_dir().join("clipleaf-probe");
    std::fs::create_dir_all(&folder)?;
    let (name, bytes) = match kind {
        "image" => ("截图 2026-12-17 14.02.png", SAMPLE_IMAGE),
        _ => ("文字 2026-12-17 14.02.txt", SAMPLES[0].as_bytes()),
    };
    let path = folder.join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

#[tauri::command(async)]
fn start_drag(app: AppHandle, window: WebviewWindow, kind: String) {
    let path = match drag_file(&kind) {
        Ok(path) => path,
        Err(error) => return report(&app, "拖出文件", Some(false), error.to_string()),
    };
    let source = window.label().to_owned();
    let before = focus::foreground();
    let started = Instant::now();
    let handle = app.clone();
    let result = on_main(&app, move |_| {
        drag::start_drag(
            &window,
            drag::DragItem::Files(vec![path]),
            drag::Image::Raw(DRAG_ICON.to_vec()),
            move |result, _| {
                report(
                    &handle,
                    "拖出文件",
                    Some(matches!(result, drag::DragResult::Dropped)),
                    format!(
                        "从 {source} 拖出 {kind}：{result:?}，{} ms",
                        started.elapsed().as_millis()
                    ),
                );
            },
            drag::Options::default(),
        )
        .map_err(|error| error.to_string())
    });
    if let Err(error) = result {
        report(&app, "拖出文件", Some(false), error);
    }
    report(
        &app,
        "拖动后的前台窗口",
        None,
        format!(
            "{} → {}",
            focus::class_and_title(before),
            focus::class_and_title(focus::foreground())
        ),
    );
}

#[tauri::command]
async fn connect_mac(app: AppHandle, code: String) {
    let logger = app.clone();
    let log = move |line: String| report(&logger, "跨设备传输", None, line);
    if let Err(error) = net::connect(&code, &log).await {
        report(&app, "跨设备传输", Some(false), format!("{error:#}"));
    } else {
        report(&app, "跨设备传输", Some(true), "完成");
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let (send, receive) = channel();
            focus::never_activate(focus::hwnd(&panel(app.handle())));
            input::install(send);
            let handle = app.handle().clone();
            std::thread::spawn(move || handle_signals(handle, receive));
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            pick,
            cancel,
            search_focused,
            note,
            set_win_v,
            recognize,
            start_drag,
            connect_mac
        ])
        .run(tauri::generate_context!())
        .expect("probe failed to start");
}
