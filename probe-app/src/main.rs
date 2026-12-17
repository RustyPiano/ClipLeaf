#![cfg_attr(windows, windows_subsystem = "windows")]

mod drag_probe;
mod focus;
mod input;
#[path = "../../probe-cli/src/net.rs"]
mod net;
mod ocr;
mod trace;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::mpsc::{channel, sync_channel, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use focus::Focus;
use input::Signal;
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
static REPORT: OnceLock<Mutex<File>> = OnceLock::new();

fn configure() -> Result<bool> {
    let mut accept_injected = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--accept-injected" {
            accept_injected = true;
        } else if arg == "--report" {
            let path = args.next().context("--report 需要文件路径")?;
            ensure!(REPORT.get().is_none(), "--report 只能指定一次");
            let file = OpenOptions::new().create(true).append(true).open(path)?;
            REPORT.set(Mutex::new(file)).expect("报告文件已打开");
        } else {
            anyhow::bail!("未知参数 {arg:?}");
        }
    }
    Ok(accept_injected)
}

#[derive(Clone, Serialize)]
struct Report {
    test: String,
    ok: Option<bool>,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    session: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    us: Option<u64>,
}

fn write_line(entry: &impl Serialize) {
    if let Some(file) = REPORT.get() {
        let mut line = serde_json::to_vec(entry).expect("无法序列化验证结果");
        line.push(b'\n');
        file.lock()
            .expect("报告文件锁异常")
            .write_all(&line)
            .expect("无法追加验证结果");
    }
}

fn report(app: &AppHandle, test: &str, ok: Option<bool>, detail: impl Into<String>) {
    publish(
        app,
        Report {
            test: test.into(),
            ok,
            detail: detail.into(),
            session: None,
            us: None,
        },
    );
}

fn publish(app: &AppHandle, entry: Report) {
    write_line(&entry);
    app.emit_to("main", "report", entry)
        .expect("无法发布验证结果");
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (start, started) = sync_channel(0);
    let (send, receive) = channel();
    app.run_on_main_thread(move || {
        if start.send(()).is_ok() {
            send.send(work()).expect("接收主线程结果的线程已退出");
        }
    })?;
    started
        .recv_timeout(input::TIMEOUT)
        .context("等待主线程开始操作超时")?;
    receive.recv()?
}

struct Session {
    id: u32,
    target: Focus,
    panel: isize,
    view: WebviewWindow,
    searched: bool,
    letters: String,
    replayed: usize,
}

impl Session {
    fn open(&mut self, app: &AppHandle, started: Instant) -> Result<()> {
        let Self {
            id, panel, target, ..
        } = *self;
        ensure!(target.window != 0 && target.window != panel, "未找到原窗口");
        let view = self.view.clone();
        on_main(app, move || {
            ensure!(
                input::active(id) && focus::foreground() == target.window,
                "打开前已切换窗口或取消"
            );
            view.eval(format!("resetPanel({id})"))?;
            focus::show(panel)
        })?;
        let current = focus::current();
        let kept = target.control != 0 && current == target;
        report(
            app,
            "打开瞬间的焦点",
            if target.control == 0 {
                None
            } else {
                Some(kept)
            },
            format!(
                "{} ms，{} → {}",
                started.elapsed().as_millis(),
                target.describe(),
                current.describe()
            ),
        );
        Ok(())
    }

    fn focus_search(&mut self, app: &AppHandle, stroke: &input::Stroke) -> Result<()> {
        let Self {
            id, panel, target, ..
        } = *self;
        trace::mark(id, "开始取得焦点", 0, 0, 0);
        let ready = input::ready(id, focus::current());
        let method = if ready {
            "无需切换前台窗口"
        } else {
            let view = self.view.clone();
            let method = on_main(app, move || {
                let current = focus::current();
                ensure!(
                    input::active(id) && (current.window == panel || current == target),
                    "输入目标已变化或已取消"
                );
                trace::mark(id, "主线程切换前台", 0, 0, 0);
                focus::no_activate(panel, false)?;
                let method = focus::activate(panel)?;
                ensure!(input::active(id), "已取消补发");
                trace::mark(id, "请求 WebView2 焦点", 0, 0, 0);
                view.as_ref().set_focus()?;
                trace::mark(id, "WebView2 调用返回", 0, 0, 0);
                view.eval(format!("focusSearch({id})"))?;
                Ok(method)
            })?;
            while !input::ready(id, focus::current()) {
                ensure!(input::active(id), "已取消补发");
                ensure!(
                    stroke.time.elapsed() < input::TIMEOUT,
                    "{method}，搜索框未取得焦点，已丢弃排队按键"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            method
        };
        ensure!(stroke.time.elapsed() < input::TIMEOUT, "{method}，补发超时");
        trace::mark(id, "焦点就绪", 0, 0, 0);
        if !self.searched || !ready {
            self.searched = true;
            report(
                app,
                "搜索框取得焦点",
                Some(true),
                format!(
                    "{method}，按键等待 {} ms",
                    stroke.time.elapsed().as_millis()
                ),
            );
        }
        Ok(())
    }

    fn handle(&mut self, app: &AppHandle, signal: &Signal) -> Result<()> {
        let id = self.id;
        match signal {
            Signal::Open(_, started) => self.open(app, *started)?,
            Signal::Move(step) => self.view.eval(format!("moveSelection({id},{step})"))?,
            Signal::Enter => self.view.eval(format!("choose({id})"))?,
            Signal::Observed(stroke) => self.letters.extend(stroke.letter()),
            _ => unreachable!(),
        }
        Ok(())
    }

    fn close(&self, app: &AppHandle, pick: Option<(usize, &'static str)>) -> Result<()> {
        let Self {
            id, panel, target, ..
        } = *self;
        let before = focus::current();
        let view = self.view.clone();
        let letters = serde_json::to_string(&self.letters)?;
        let replayed = self.replayed;
        let restore = on_main(app, move || {
            let finish = view.eval(format!("finishPanel({id},{letters},{replayed})"));
            let method = focus::hide(panel, target.window).context("恢复原窗口失败")?;
            finish?;
            Ok(method)
        })?;
        let after = focus::current();
        if self.searched {
            let restored = (before.window == panel || before.window == target.window)
                .then_some(after.window == target.window);
            report(
                app,
                "关闭小窗口",
                restored,
                format!("{restore}，当前前台为 {}", after.describe()),
            );
        } else {
            let activated = input::was_activated(id);
            let kept = !activated && target == before && target == after;
            report(
                app,
                "原输入框焦点检查",
                (target.control != 0).then_some(kept),
                format!(
                    "{} → {} → {}，检测到小窗口激活={activated}，{restore}",
                    target.describe(),
                    before.describe(),
                    after.describe()
                ),
            );
        }
        if let Some((index, way)) = pick {
            ensure!(
                target.control != 0 && (before == target || before.window == panel),
                "原输入框未知或已切换，未粘贴"
            );
            let text = SAMPLES
                .get(index)
                .ok_or_else(|| anyhow::anyhow!("无效的样例序号"))?;
            arboard::Clipboard::new()?.set_text(*text)?;
            input::paste(id, target)?;
            report(
                app,
                "粘贴快捷键",
                None,
                format!(
                    "{way}，已向 {} 发送 Ctrl+V，预期为“{text}”",
                    target.describe()
                ),
            );
        }
        Ok(())
    }
}

fn handle_signals(
    app: AppHandle,
    view: WebviewWindow,
    panel: isize,
    signals: Receiver<(u32, Signal)>,
) {
    let mut session = None;
    let mut deferred = None;
    while let Some((id, signal)) = deferred.take().or_else(|| signals.recv().ok()) {
        if let Signal::Error(message) = signal {
            report(&app, "键盘钩子", Some(false), message);
            continue;
        }
        if let Signal::Open(target, _) = signal {
            session = Some(Session {
                id,
                target,
                panel,
                view: view.clone(),
                searched: false,
                letters: String::new(),
                replayed: 0,
            });
        }
        if let Signal::Close(pick) = signal {
            if let Some(current) = session.take_if(|s| s.id == id) {
                if let Err(error) = current.close(&app, pick) {
                    report(&app, "关闭或粘贴", Some(false), format!("{error:#}"));
                }
            }
            continue;
        }
        let current = session.as_mut().filter(|s| s.id == id);
        let result = match signal {
            Signal::Type(first) => {
                let Some(current) = current.filter(|_| input::active(id)) else {
                    input::consumed(1);
                    continue;
                };
                let mut batch = vec![first];
                let result = current.focus_search(&app, &batch[0]).and_then(|()| {
                    for next in signals.try_iter() {
                        match next {
                            (session_id, Signal::Type(stroke)) if session_id == id => {
                                batch.push(stroke)
                            }
                            other => {
                                deferred = Some(other);
                                break;
                            }
                        }
                    }
                    input::replay(id, &batch)
                });
                current
                    .letters
                    .extend(batch.iter().filter_map(input::Stroke::letter));
                if result.is_ok() {
                    current.replayed += batch.len();
                }
                input::consumed(batch.len());
                result
            }
            other => {
                let Some(current) = current else { continue };
                if !input::active(id) && !matches!(other, Signal::Observed(_)) {
                    continue;
                }
                current.handle(&app, &other)
            }
        };
        if let Err(error) = result {
            if input::close(id, None) {
                report(&app, "小窗口", Some(false), format!("{error:#}"));
            }
        }
    }
}

#[tauri::command]
fn pick(id: u32, index: usize, mouse: bool) {
    input::close(id, Some((index, if mouse { "鼠标" } else { "回车" })));
}

#[tauri::command]
fn cancel(id: u32) {
    input::close(id, None);
}

#[tauri::command]
fn search_focus(id: u32, focused: bool) {
    input::search_focus(id, focused);
}

#[tauri::command]
fn note(
    app: AppHandle,
    test: String,
    ok: Option<bool>,
    detail: String,
    session: Option<u32>,
    us: Option<u64>,
) {
    publish(
        &app,
        Report {
            test,
            ok,
            detail,
            session,
            us,
        },
    );
}

#[tauri::command]
async fn recognize(app: AppHandle, from_clipboard: bool) {
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<String> {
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
    })
    .await;
    match result {
        Ok(Ok(text)) => report(&app, "识别出非空文字", Some(true), text),
        Ok(Err(error)) => report(&app, "图片文字识别", Some(false), format!("{error:#}")),
        Err(error) => report(&app, "识别线程", Some(false), error.to_string()),
    }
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

fn main() -> Result<()> {
    let accept_injected = configure()?;
    let smoke = accept_injected && REPORT.get().is_some();
    if smoke {
        trace::start();
    }
    tauri::Builder::default()
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .on_page_load(move |view, page| {
            if smoke
                && view.label() == "panel"
                && matches!(page.event(), tauri::webview::PageLoadEvent::Finished)
            {
                view.eval("enableSmoke()").expect("无法初始化自动测试");
            }
        })
        .setup(move |app| {
            let (send, receive) = channel();
            let view = app.get_webview_window("panel").expect("找不到小窗口");
            let panel = view.hwnd()?.0 as isize;
            focus::no_activate(panel, true)?;
            input::install(panel, send, accept_injected)?;
            if smoke {
                report(app.handle(), "键盘钩子就绪", None, panel.to_string());
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || handle_signals(handle, view, panel, receive));
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("panel", tauri::WindowEvent::Focused(true)) => input::panel_activated(),
            ("panel", tauri::WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                input::cancel_current();
            }
            ("main", tauri::WindowEvent::Destroyed) => window.app_handle().exit(0),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            pick,
            cancel,
            search_focus,
            note,
            recognize,
            drag_probe::start_drag,
            connect_mac
        ])
        .run(tauri::generate_context!())
        .context("验证程序启动失败")?;
    Ok(())
}
