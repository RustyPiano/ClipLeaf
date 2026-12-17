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
static INJECTED_DOWN: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static RELEASES: AtomicUsize = AtomicUsize::new(0);
static DESTINATION: AtomicIsize = AtomicIsize::new(0);
static CONTROL: AtomicIsize = AtomicIsize::new(0);
static REPLAY: AtomicU32 = AtomicU32::new(0);
static BLOCKED: AtomicBool = AtomicBool::new(false);
pub static DRAGGING: AtomicBool = AtomicBool::new(false);
const OWN_INPUT: usize = 0xC11F3001;
const MASK_INPUT: usize = OWN_INPUT + 1;
const MASK_WIN: u32 = WM_APP + 1;
const CLOSING: u32 = u32::MAX;
pub const TIMEOUT: Duration = Duration::from_millis(1000);

pub fn install(panel: isize, signals: Sender<(u32, Signal)>, accept_injected: bool) -> Result<()> {
    ACCEPT_INJECTED.store(accept_injected, SeqCst);
    PANEL.store(panel, SeqCst);
    ensure!(SIGNALS.set(signals).is_ok(), "键盘钩子已安装");
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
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
                _ if message.message == MASK_WIN => {
                    let mask = VIRTUAL_KEY(0xe8);
                    if !win_held() || !send(&pair(mask, 0, false, MASK_INPUT)) {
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
        SEARCH.store(id, SeqCst);
    } else if !focused {
        let _ = SEARCH.compare_exchange(id, 0, SeqCst, SeqCst);
    }
}

pub fn ready(id: u32, current: Focus) -> bool {
    active(id) && SEARCH.load(SeqCst) == id && current.is_child_of(PANEL.load(SeqCst))
}

pub fn consumed() {
    PENDING.fetch_sub(1, SeqCst);
}

fn signal(id: u32, event: Signal) -> bool {
    SIGNALS
        .get()
        .is_some_and(|sender| sender.send((id, event)).is_ok())
}

pub fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn win_held() -> bool {
    held(VK_LWIN) || held(VK_RWIN)
}

fn shortcut_held() -> bool {
    win_held() || held(VK_MENU) || held(VK_CONTROL)
}

unsafe extern "system" fn on_keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = &*(data.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if key.dwExtraInfo == OWN_INPUT && key.vkCode < 256 {
            let pressed = &INJECTED_DOWN[key.vkCode as usize];
            if down {
                if BLOCKED.load(SeqCst) || !destination_matches() {
                    BLOCKED.store(true, SeqCst);
                    return LRESULT(1);
                }
                pressed.store(true, SeqCst);
            } else {
                let paired = pressed.swap(false, SeqCst);
                RELEASES.fetch_add(1, SeqCst);
                if !paired {
                    return LRESULT(1);
                }
            }
        } else if key.dwExtraInfo != MASK_INPUT
            && (!key.flags.contains(LLKHF_INJECTED) || ACCEPT_INJECTED.load(SeqCst))
            && key.vkCode < 256
            && swallow(key, down)
        {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, message, data)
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
    let current = focus::current();
    let panel = PANEL.load(SeqCst);
    let pending = PENDING.load(SeqCst) != 0;
    if pending && event.time.wrapping_sub(PENDING_SINCE.load(SeqCst)) >= TIMEOUT.as_millis() as u32
    {
        if close(id, None) {
            signal(id, Signal::Error("等待焦点切换超时，已停止拦截按键".into()));
        }
        return key == VK_ESCAPE;
    }
    if current.window == panel {
        PANEL_ACTIVATED.store(id, SeqCst);
    }
    if current.window != TARGET.load(SeqCst)
        && current.window != panel
        && !(pending && current.window == 0)
    {
        close(id, None);
        return false;
    }
    if held(VK_CONTROL) {
        return !held(VK_SHIFT)
            && (0x31..=0x34).contains(&key.0)
            && close(id, Some(((key.0 - 0x31) as usize, "Ctrl+数字")));
    }
    let focused = ready(id, current);
    if !focused || pending {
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
        shift: held(VK_SHIFT),
        caps: CAPS.load(SeqCst),
        time: Instant::now(),
    };
    if focused && !pending {
        signal(id, Signal::Observed(stroke));
        return false;
    }
    if PENDING.fetch_add(1, SeqCst) == 0 {
        PENDING_SINCE.store(event.time, SeqCst);
    }
    if signal(id, Signal::Type(stroke)) {
        true
    } else {
        consumed();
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

fn send(events: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) } as usize;
    if sent == events.len() {
        return true;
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
    false
}

fn destination_matches() -> bool {
    let id = REPLAY.load(SeqCst);
    let current = focus::current();
    current.window == DESTINATION.load(SeqCst)
        && current.control != 0
        && current.control == CONTROL.load(SeqCst)
        && if id == 0 {
            ACTIVE.load(SeqCst) == 0
        } else {
            ready(id, current)
        }
}

fn inject(id: u32, target: Focus, events: &[INPUT]) -> Result<()> {
    REPLAY.store(id, SeqCst);
    DESTINATION.store(target.window, SeqCst);
    CONTROL.store(target.control, SeqCst);
    RELEASES.store(0, SeqCst);
    BLOCKED.store(false, SeqCst);
    ensure!(destination_matches(), "输入目标已改变");
    if !send(events) {
        BLOCKED.store(true, SeqCst);
        bail!("SendInput 未完整发送，已尝试松开按键");
    }
    let started = Instant::now();
    while RELEASES.load(SeqCst) < events.len() / 2 {
        if started.elapsed() >= Duration::from_millis(150) {
            BLOCKED.store(true, SeqCst);
            bail!("钩子未确认补发的松键事件");
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    ensure!(!BLOCKED.load(SeqCst), "焦点改变，钩子已拦截补发");
    Ok(())
}

pub fn replay(id: u32, stroke: &Stroke) -> Result<()> {
    while shortcut_held() || (held(VK_SHIFT) && !stroke.shift) {
        ensure!(
            active(id) && stroke.time.elapsed() < TIMEOUT,
            "等待修饰键松开超时或操作已取消"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    ensure!(
        stroke.caps == CAPS.load(SeqCst),
        "补发前 CapsLock 已切换，已停止输入"
    );
    let keys = pair(stroke.key, stroke.scan, stroke.extended, OWN_INPUT);
    if stroke.shift && !held(VK_SHIFT) {
        let [down, up] = pair(VK_LSHIFT, 0x2a, false, OWN_INPUT);
        inject(id, focus::current(), &[down, keys[0], keys[1], up])
    } else {
        inject(id, focus::current(), &keys)
    }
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
    let [ctrl_down, ctrl_up] = pair(VK_LCONTROL, 0x1d, false, OWN_INPUT);
    let [down, up] = pair(VK_V, 0x2f, false, OWN_INPUT);
    inject(0, target, &[ctrl_down, down, up, ctrl_up])
}
