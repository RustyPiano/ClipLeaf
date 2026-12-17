use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Result};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::focus::{self, Focus};
use crate::trace;

pub enum Signal {
    Open(Focus, Instant),
    Move(i32),
    Enter,
    Close(Option<(usize, &'static str)>),
    Type(Stroke),
    Observed(Stroke),
    Error(String),
}

pub struct Stroke {
    key: VIRTUAL_KEY,
    scan: u16,
    extended: bool,
    shift: bool,
    caps: bool,
    pub time: Instant,
}

impl Stroke {
    pub fn letter(&self) -> Option<char> {
        if !(0x41..=0x5a).contains(&self.key.0) {
            return None;
        }
        let letter = char::from(self.key.0 as u8);
        Some(if self.shift ^ self.caps {
            letter
        } else {
            letter.to_ascii_lowercase()
        })
    }
}

static SIGNALS: OnceLock<Sender<(u32, Signal)>> = OnceLock::new();
static ACCEPT_INJECTED: AtomicBool = AtomicBool::new(false);
static PANEL: AtomicIsize = AtomicIsize::new(0);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static NEXT: AtomicU32 = AtomicU32::new(1);
static ACTIVE: AtomicU32 = AtomicU32::new(0);
static SEARCH: AtomicU32 = AtomicU32::new(0);
static PANEL_ACTIVATED: AtomicU32 = AtomicU32::new(0);
static PENDING: AtomicUsize = AtomicUsize::new(0);
static PENDING_SINCE: AtomicU32 = AtomicU32::new(0);
static CAPS: AtomicBool = AtomicBool::new(false);
static DOWN: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static SWALLOWED: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static REJECTED: [AtomicUsize; 256] = [const { AtomicUsize::new(0) }; 256];
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static DESTINATION: AtomicIsize = AtomicIsize::new(0);
static CONTROL: AtomicIsize = AtomicIsize::new(0);
static BLOCKED: AtomicUsize = AtomicUsize::new(0);
pub static DRAGGING: AtomicBool = AtomicBool::new(false);
const REPLAY: usize = 0x434c0000;
const PASTE: usize = 0x434d0000;
const MASK_INPUT: usize = 0x434e0000;
const TRACE_MESSAGE: u32 = WM_APP + 2;
const MASK_WIN: u32 = WM_APP + 1;
const CLOSING: u32 = u32::MAX;
pub const TIMEOUT: Duration = Duration::from_millis(1000);

pub fn install(panel: isize, signals: Sender<(u32, Signal)>, accept_injected: bool) -> Result<()> {
    ACCEPT_INJECTED.store(accept_injected, SeqCst);
    PANEL.store(panel, SeqCst);
    ensure!(SIGNALS.set(signals).is_ok(), "键盘钩子已安装");
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        HOOK_THREAD.store(GetCurrentThreadId(), SeqCst);
        CAPS.store(GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0, SeqCst);
        let hook = GetModuleHandleW(None)
            .and_then(|module| SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_keyboard), module, 0));
        let hook = match hook {
            Ok(hook) => hook,
            Err(error) => {
                tx.send(Err(error)).expect("启动线程已退出");
                return;
            }
        };
        tx.send(Ok(())).expect("启动线程已退出");
        let mut message = MSG::default();
        loop {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => {
                    signal(
                        0,
                        Signal::Error(windows::core::Error::from_win32().to_string()),
                    );
                    break;
                }
                0 => break,
                _ if message.message == TRACE_MESSAGE => {
                    trace::mark(
                        message.wParam.0 as u32,
                        "钩子线程响应",
                        0,
                        message.lParam.0 as usize,
                        0,
                    );
                }
                _ if message.message == MASK_WIN => {
                    let mask = VIRTUAL_KEY(0xe8);
                    if !win_held() || send(&pair(mask, 0, false, MASK_INPUT)) != 2 {
                        signal(0, Signal::Error("未能在 Win 松开前屏蔽开始菜单".into()));
                    }
                }
                _ => {
                    DispatchMessageW(&message);
                }
            }
        }
        if let Err(error) = UnhookWindowsHookEx(hook) {
            signal(0, Signal::Error(error.to_string()));
        }
    });
    rx.recv()??;
    Ok(())
}

pub fn active(id: u32) -> bool {
    id != 0 && id != CLOSING && ACTIVE.load(SeqCst) == id
}

pub fn panel_activated() {
    let id = ACTIVE.load(SeqCst);
    if focus::foreground() == PANEL.load(SeqCst) && active(id) {
        PANEL_ACTIVATED.store(id, SeqCst);
    }
}

pub fn was_activated(id: u32) -> bool {
    PANEL_ACTIVATED.load(SeqCst) == id
}

pub fn cancel_current() {
    close(ACTIVE.load(SeqCst), None);
}

pub fn close(id: u32, pick: Option<(usize, &'static str)>) -> bool {
    if id == 0
        || id == CLOSING
        || ACTIVE
            .compare_exchange(id, CLOSING, SeqCst, SeqCst)
            .is_err()
    {
        return false;
    }
    let sent = signal(id, Signal::Close(pick));
    ACTIVE.store(0, SeqCst);
    sent
}

pub fn search_focus(id: u32, focused: bool) {
    if focused && active(id) {
        trace::mark(id, "搜索框焦点回调", 0, 0, 0);
        SEARCH.store(id, SeqCst);
    } else if !focused {
        let _ = SEARCH.compare_exchange(id, 0, SeqCst, SeqCst);
    }
}

pub fn ready(id: u32, current: Focus) -> bool {
    active(id) && SEARCH.load(SeqCst) == id && current.is_child_of(PANEL.load(SeqCst))
}

pub fn consumed(count: usize) {
    PENDING.fetch_sub(count, SeqCst);
}

fn signal(id: u32, event: Signal) -> bool {
    SIGNALS
        .get()
        .is_some_and(|sender| sender.send((id, event)).is_ok())
}

pub fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn shift_held() -> bool {
    [VK_LSHIFT, VK_RSHIFT]
        .into_iter()
        .any(|key| DOWN[key.0 as usize].load(SeqCst))
}

fn win_held() -> bool {
    held(VK_LWIN) || held(VK_RWIN)
}

fn shortcut_held() -> bool {
    win_held() || held(VK_MENU) || held(VK_CONTROL)
}

unsafe extern "system" fn on_keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        return CallNextHookEx(None, code, message, data);
    }
    let key = &*(data.0 as *const KBDLLHOOKSTRUCT);
    let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let tag = key.dwExtraInfo;
    let id = ACTIVE.load(SeqCst);
    let trace_key = trace::enabled() && (id != 0 || key.flags.contains(LLKHF_INJECTED));
    if trace_key {
        trace::mark(
            id,
            if down { "钩子按下" } else { "钩子松开" },
            key.vkCode,
            tag,
            key.flags.0 as usize,
        );
    }
    let block = key.vkCode < 256
        && match tag & !0xffff {
            REPLAY | PASTE => guard_injected(key, down),
            _ => {
                tag != MASK_INPUT
                    && (!key.flags.contains(LLKHF_INJECTED) || ACCEPT_INJECTED.load(SeqCst))
                    && swallow(key, down)
            }
        };
    let result = if block {
        LRESULT(1)
    } else {
        CallNextHookEx(None, code, message, data)
    };
    if trace_key {
        trace::mark(
            id,
            if block {
                "钩子拦截"
            } else {
                "钩子放行"
            },
            key.vkCode,
            tag,
            result.0 as usize,
        );
    }
    result
}

fn guard_injected(key: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    let tag = key.dwExtraInfo;
    let rejected = &REJECTED[key.vkCode as usize];
    if !down {
        return rejected.compare_exchange(tag, 0, SeqCst, SeqCst).is_ok();
    }
    let id = NEXT.load(SeqCst).wrapping_sub(1);
    let valid = if tag == input_tag(REPLAY, id) {
        active(id) && SEARCH.load(SeqCst) == id && focus::foreground() == PANEL.load(SeqCst)
    } else {
        tag == input_tag(PASTE, id)
            && ACTIVE.load(SeqCst) == 0
            && focus::current()
                == Focus {
                    window: DESTINATION.load(SeqCst),
                    control: CONTROL.load(SeqCst),
                }
    };
    let block = !valid || BLOCKED.load(SeqCst) == tag;
    if block {
        rejected.store(tag, SeqCst);
        if !valid && BLOCKED.swap(tag, SeqCst) != tag {
            signal(id, Signal::Error("输入目标改变，已拦截注入按键".into()));
            if tag == input_tag(REPLAY, id) {
                close(id, None);
            }
        }
    }
    block
}

fn input_tag(kind: usize, id: u32) -> usize {
    kind | (id as usize & 0xffff)
}

fn swallow(event: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    let index = event.vkCode as usize;
    let repeated = DOWN[index].swap(down, SeqCst);
    if !down {
        return SWALLOWED[index].swap(false, SeqCst);
    }
    let key = VIRTUAL_KEY(index as u16);
    if key == VK_CAPITAL && !repeated {
        CAPS.fetch_xor(true, SeqCst);
    }
    let swallowed = SWALLOWED[index].load(SeqCst);
    if repeated && (!swallowed || !matches!(key, VK_UP | VK_DOWN | VK_BACK)) {
        return swallowed;
    }
    let block = route(key, event) || swallowed;
    SWALLOWED[index].store(block, SeqCst);
    block
}

fn route(key: VIRTUAL_KEY, event: &KBDLLHOOKSTRUCT) -> bool {
    let id = ACTIVE.load(SeqCst);
    if win_held() {
        if key != VK_V || held(VK_MENU) || held(VK_CONTROL) || held(VK_SHIFT) {
            return false;
        }
        if unsafe { PostThreadMessageW(GetCurrentThreadId(), MASK_WIN, WPARAM(0), LPARAM(0)) }
            .is_err()
        {
            return false;
        }
        if id != 0 {
            close(id, None);
            return true;
        }
        let target = focus::current();
        let id = NEXT.fetch_add(1, SeqCst);
        PENDING_SINCE.store(event.time, SeqCst);
        TARGET.store(target.window, SeqCst);
        ACTIVE.store(id, SeqCst);
        if !signal(id, Signal::Open(target, Instant::now())) {
            ACTIVE.store(0, SeqCst);
            return false;
        }
        return true;
    }
    if id == 0 || id == CLOSING || DRAGGING.load(SeqCst) || held(VK_MENU) {
        return false;
    }
    let window = focus::foreground();
    let panel = PANEL.load(SeqCst);
    let pending = PENDING.load(SeqCst) != 0;
    if pending && event.time.wrapping_sub(PENDING_SINCE.load(SeqCst)) >= TIMEOUT.as_millis() as u32
    {
        if close(id, None) {
            signal(id, Signal::Error("等待焦点切换超时，已停止拦截按键".into()));
        }
        return key == VK_ESCAPE;
    }
    if window == panel {
        PANEL_ACTIVATED.store(id, SeqCst);
    }
    if window != TARGET.load(SeqCst) && window != panel && !(pending && window == 0) {
        close(id, None);
        return false;
    }
    if held(VK_CONTROL) {
        return !held(VK_SHIFT)
            && (0x31..=0x34).contains(&key.0)
            && close(id, Some(((key.0 - 0x31) as usize, "Ctrl+数字")));
    }
    let focused = if !pending && window == panel && SEARCH.load(SeqCst) == id {
        trace::mark(id, "钩子查询焦点", event.vkCode, event.dwExtraInfo, 0);
        let is_ready = ready(id, focus::current());
        trace::mark(
            id,
            "钩子查询返回",
            event.vkCode,
            event.dwExtraInfo,
            is_ready as usize,
        );
        is_ready
    } else {
        false
    };
    if !focused {
        match key {
            VK_ESCAPE => return close(id, None),
            VK_UP if !pending => return signal(id, Signal::Move(-1)),
            VK_DOWN if !pending => return signal(id, Signal::Move(1)),
            VK_RETURN if !pending => return signal(id, Signal::Enter),
            _ => {}
        }
    }
    let typing = matches!(key, VK_SPACE | VK_BACK | VK_OEM_102)
        || matches!(key.0, 0x30..=0x39 | 0x41..=0x5a | 0x60..=0x6f | 0xba..=0xc0 | 0xdb..=0xdf);
    if !typing
        && !(pending
            && matches!(
                key,
                VK_RETURN | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_DELETE
            ))
    {
        return false;
    }
    let stroke = Stroke {
        key,
        scan: event.scanCode as u16,
        extended: event.flags.contains(LLKHF_EXTENDED),
        shift: shift_held(),
        caps: CAPS.load(SeqCst),
        time: Instant::now(),
    };
    if focused {
        trace::mark(id, "直接放行", event.vkCode, event.dwExtraInfo, 0);
        signal(id, Signal::Observed(stroke));
        return false;
    }
    if PENDING.fetch_add(1, SeqCst) == 0 {
        PENDING_SINCE.store(event.time, SeqCst);
    }
    trace::mark(
        id,
        "入队",
        event.vkCode,
        event.dwExtraInfo,
        PENDING.load(SeqCst),
    );
    if signal(id, Signal::Type(stroke)) {
        true
    } else {
        consumed(1);
        close(id, None);
        false
    }
}

fn key_event(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, tag: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: tag,
            },
        },
    }
}

fn pair(key: VIRTUAL_KEY, scan: u16, extended: bool, tag: usize) -> [INPUT; 2] {
    let flags = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    [
        key_event(key, scan, flags, tag),
        key_event(key, scan, flags | KEYEVENTF_KEYUP, tag),
    ]
}

fn send(events: &[INPUT]) -> usize {
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) } as usize;
    if sent == events.len() {
        return sent;
    }
    for event in &events[sent..] {
        let key = unsafe { event.Anonymous.ki };
        if key.dwFlags.contains(KEYEVENTF_KEYUP)
            && events[..sent]
                .iter()
                .any(|e| unsafe { e.Anonymous.ki.wVk == key.wVk })
            && unsafe { SendInput(std::slice::from_ref(event), size_of::<INPUT>() as i32) } != 1
        {
            signal(0, Signal::Error(format!("无法松开虚拟键 {:#x}", key.wVk.0)));
        }
    }
    sent
}

fn inject(id: u32, tag: usize, events: &[INPUT]) -> Result<()> {
    trace::mark(id, "SendInput 开始", 0, tag, events.len());
    let sent = send(events);
    trace::mark(id, "SendInput 返回", 0, tag, sent);
    if trace::enabled() {
        let posted = unsafe {
            PostThreadMessageW(
                HOOK_THREAD.load(SeqCst),
                TRACE_MESSAGE,
                WPARAM(id as usize),
                LPARAM(tag as isize),
            )
        };
        if let Err(error) = posted {
            signal(id, Signal::Error(format!("无法检测钩子线程响应，{error}")));
        }
    }
    ensure!(sent == events.len(), "SendInput 未完整发送，已尝试松开按键");
    ensure!(BLOCKED.load(SeqCst) != tag, "焦点改变，钩子已拦截补发");
    Ok(())
}

pub fn replay(id: u32, strokes: &[Stroke]) -> Result<()> {
    let tag = input_tag(REPLAY, id);
    while shortcut_held() || (shift_held() && strokes.iter().any(|s| !s.shift)) {
        ensure!(
            active(id) && strokes[0].time.elapsed() < TIMEOUT,
            "等待修饰键松开超时或操作已取消"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let physical_shift = shift_held();
    let mut events = Vec::with_capacity(strokes.len() * 2);
    for stroke in strokes {
        ensure!(
            stroke.caps == CAPS.load(SeqCst),
            "补发前 CapsLock 已切换，已停止输入"
        );
        let keys = pair(stroke.key, stroke.scan, stroke.extended, tag);
        if stroke.shift && !physical_shift {
            let [down, up] = pair(VK_LSHIFT, 0x2a, false, tag);
            events.extend([down, keys[0], keys[1], up]);
        } else {
            events.extend(keys);
        }
        trace::mark(id, "加入补发批次", stroke.key.0 as u32, tag, events.len());
    }
    ensure!(ready(id, focus::current()), "搜索框已失去焦点");
    ensure!(strokes[0].time.elapsed() < TIMEOUT, "补发超时");
    inject(id, tag, &events)
}

pub fn paste(id: u32, target: Focus) -> Result<()> {
    let start = Instant::now();
    while shortcut_held() || held(VK_SHIFT) || held(VK_V) || focus::current() != target {
        if start.elapsed() > TIMEOUT || ACTIVE.load(SeqCst) != 0 {
            bail!("原输入框未恢复、修饰键未松开或已重新打开小窗口");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    ensure!(
        NEXT.load(SeqCst) == id.wrapping_add(1),
        "小窗口已重新打开，取消粘贴"
    );
    let tag = input_tag(PASTE, id);
    DESTINATION.store(target.window, SeqCst);
    CONTROL.store(target.control, SeqCst);
    ensure!(
        target.control != 0 && focus::current() == target && ACTIVE.load(SeqCst) == 0,
        "输入目标已改变"
    );
    let [ctrl_down, ctrl_up] = pair(VK_LCONTROL, 0x1d, false, tag);
    let [down, up] = pair(VK_V, 0x2f, false, tag);
    inject(id, tag, &[ctrl_down, down, up, ctrl_up])
}
