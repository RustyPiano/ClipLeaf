use std::cell::RefCell;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_0, VK_1, VK_9, VK_A, VK_BACK,
    VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_OEM_102, VK_PRIOR, VK_RCONTROL, VK_RETURN,
    VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_V, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMEOUT_MS: u32 = 1000;
const TIMEOUT: Duration = Duration::from_millis(1000);
const WM_MASK_MENU: u32 = WM_APP + 1;
const WM_SET_MOUSE_HOOK: u32 = WM_APP + 2;
const MASK_TAG: usize = 0x434e0000;
const REPLAY_TAG: usize = 0x434c0000;
const MOD_CTRL: u32 = 1;
const MOD_ALT: u32 = 2;
const MOD_SHIFT: u32 = 4;
const MOD_WIN: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stroke {
    pub key: u16,
    pub scan: u16,
    pub extended: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub caps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrontendKey {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    PageDown,
    PageUp,
    Home,
    End,
    Enter,
    Escape,
    Digit(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyEvent {
    pub key: FrontendKey,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RouteAction {
    None,
    Frontend(KeyEvent),
    Queue(Stroke),
    WinVToggle,
    Timeout,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Outcome {
    pub swallow: bool,
    pub action: RouteAction,
}

impl Outcome {
    fn pass() -> Self {
        Self {
            swallow: false,
            action: RouteAction::None,
        }
    }

    fn swallow(action: RouteAction) -> Self {
        Self {
            swallow: true,
            action,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct RouteContext {
    pub win_v_enabled: bool,
    pub holding: bool,
    pub session_active: bool,
    pub pinned: bool,
    pub window_focused: bool,
    pub focus_taken: bool,
    pub foreground: isize,
    pub target: isize,
    pub panel: isize,
    pub pending: bool,
    pub pending_since: u32,
    pub now_ms: u32,
}

#[derive(Clone, Copy)]
struct Modifiers {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
}

#[derive(Clone)]
struct KeyState {
    down: [bool; 256],
    swallowed: [bool; 256],
    caps: bool,
}

impl KeyState {
    fn new(caps: bool) -> Self {
        Self {
            down: [false; 256],
            swallowed: [false; 256],
            caps,
        }
    }

    fn clear(&mut self, caps: bool) {
        self.down = [false; 256];
        self.swallowed = [false; 256];
        self.caps = caps;
    }

    fn held_any(&self, keys: &[VIRTUAL_KEY]) -> bool {
        keys.iter().any(|key| self.down[key.0 as usize])
    }

    fn modifiers(&self) -> Modifiers {
        Modifiers {
            ctrl: self.held_any(&[VK_LCONTROL, VK_RCONTROL, VK_CONTROL]),
            alt: self.held_any(&[VK_LMENU, VK_RMENU, VK_MENU]),
            shift: self.held_any(&[VK_LSHIFT, VK_RSHIFT, VK_SHIFT]),
            win: self.held_any(&[VK_LWIN, VK_RWIN]),
        }
    }

    fn modifier_bits(&self) -> u32 {
        let modifiers = self.modifiers();
        (if modifiers.ctrl { MOD_CTRL } else { 0 })
            | (if modifiers.alt { MOD_ALT } else { 0 })
            | (if modifiers.shift { MOD_SHIFT } else { 0 })
            | (if modifiers.win { MOD_WIN } else { 0 })
    }

    fn caps(&self) -> bool {
        self.caps
    }

    fn is_modifier_key(key: u16) -> bool {
        [
            VK_LSHIFT.0,
            VK_RSHIFT.0,
            VK_SHIFT.0,
            VK_LCONTROL.0,
            VK_RCONTROL.0,
            VK_CONTROL.0,
            VK_LMENU.0,
            VK_RMENU.0,
            VK_MENU.0,
            VK_LWIN.0,
            VK_RWIN.0,
            VK_CAPITAL.0,
        ]
        .contains(&key)
    }

    fn is_typeable(key: u16) -> bool {
        [VK_SPACE.0, VK_OEM_102.0].contains(&key)
            || (VK_0.0..=VK_9.0).contains(&key)
            || (VK_A.0..=VK_Z.0).contains(&key)
            || (0x60..=0x6f).contains(&key)
            || (0xba..=0xc0).contains(&key)
            || (0xdb..=0xdf).contains(&key)
    }

    fn arrow(key: u16) -> Option<FrontendKey> {
        if key == VK_UP.0 {
            Some(FrontendKey::ArrowUp)
        } else if key == VK_DOWN.0 {
            Some(FrontendKey::ArrowDown)
        } else if key == VK_LEFT.0 {
            Some(FrontendKey::ArrowLeft)
        } else if key == VK_RIGHT.0 {
            Some(FrontendKey::ArrowRight)
        } else {
            None
        }
    }

    fn stroke(
        &self,
        key: u16,
        scan: u16,
        extended: bool,
        modifiers: Modifiers,
        ctrl: bool,
        alt: bool,
    ) -> Stroke {
        Stroke {
            key,
            scan,
            extended,
            shift: modifiers.shift,
            ctrl,
            alt,
            caps: self.caps,
        }
    }

    fn handle(
        &mut self,
        key: u16,
        scan: u16,
        extended: bool,
        down: bool,
        context: &RouteContext,
    ) -> Outcome {
        let index = key as usize;
        if index >= self.down.len() {
            return Outcome::pass();
        }
        let repeated = self.down[index];
        self.down[index] = down;
        if !down {
            let swallowed = self.swallowed[index];
            self.swallowed[index] = false;
            return Outcome {
                swallow: swallowed,
                action: RouteAction::None,
            };
        }
        if key == VK_CAPITAL.0 && !repeated {
            self.caps = !self.caps;
        }
        let swallowed_before = self.swallowed[index];
        if repeated && !swallowed_before {
            return Outcome::pass();
        }
        if repeated && ![VK_UP.0, VK_DOWN.0, VK_BACK.0, VK_DELETE.0].contains(&key) {
            if context.window_focused {
                self.swallowed[index] = false;
                return Outcome::pass();
            }
            return Outcome::swallow(RouteAction::None);
        }
        let outcome = self.route(key, scan, extended, context, repeated);
        let block = if context.window_focused && repeated {
            outcome.swallow
        } else {
            outcome.swallow || swallowed_before
        };
        self.swallowed[index] = block;
        Outcome {
            swallow: block,
            action: outcome.action,
        }
    }

    fn route(
        &mut self,
        key: u16,
        scan: u16,
        extended: bool,
        context: &RouteContext,
        repeated: bool,
    ) -> Outcome {
        if Self::is_modifier_key(key) {
            return Outcome::pass();
        }
        let modifiers = self.modifiers();
        let cycling = context.session_active && context.holding && modifiers.win;
        if modifiers.win {
            if context.win_v_enabled
                && key == VK_V.0
                && !modifiers.ctrl
                && !modifiers.alt
                && !modifiers.shift
            {
                return Outcome::swallow(RouteAction::WinVToggle);
            }
            if !cycling
                || !((context.win_v_enabled
                    && key == VK_V.0
                    && modifiers.shift
                    && !modifiers.ctrl
                    && !modifiers.alt)
                    || [VK_UP.0, VK_DOWN.0, VK_RETURN.0, VK_ESCAPE.0].contains(&key)
                    || (VK_1.0..=VK_9.0).contains(&key))
            {
                return Outcome::pass();
            }
        }
        if !context.session_active
            || context.pinned
            || context.window_focused
            || (context.focus_taken && !context.pending)
        {
            return Outcome::pass();
        }
        if context.pending && context.now_ms.wrapping_sub(context.pending_since) >= TIMEOUT_MS {
            return Outcome {
                swallow: key == VK_ESCAPE.0,
                action: RouteAction::Timeout,
            };
        }
        if context.foreground != 0
            && context.foreground != context.panel
            && context.foreground != context.target
        {
            return Outcome {
                swallow: false,
                action: RouteAction::Dismiss,
            };
        }
        let event = |frontend_key| KeyEvent {
            key: frontend_key,
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            repeat: repeated,
        };
        if cycling && key == VK_V.0 {
            return Outcome::swallow(RouteAction::Frontend(event(FrontendKey::ArrowUp)));
        }
        if (cycling || (modifiers.ctrl && !modifiers.alt && !modifiers.shift))
            && (VK_1.0..=VK_9.0).contains(&key)
        {
            return Outcome::swallow(RouteAction::Frontend(event(FrontendKey::Digit(
                (key - VK_0.0) as u8,
            ))));
        }
        if key == VK_ESCAPE.0 && (cycling || (!modifiers.ctrl && !modifiers.alt)) {
            return Outcome::swallow(RouteAction::Frontend(event(FrontendKey::Escape)));
        }
        if key == VK_RETURN.0 {
            return Outcome::swallow(RouteAction::Frontend(event(FrontendKey::Enter)));
        }
        if let Some(arrow) = Self::arrow(key) {
            return Outcome::swallow(RouteAction::Frontend(event(arrow)));
        }
        if !modifiers.alt && !modifiers.ctrl && !modifiers.shift {
            let navigation = match key {
                k if k == VK_HOME.0 => Some(FrontendKey::Home),
                k if k == VK_END.0 => Some(FrontendKey::End),
                k if k == VK_PRIOR.0 => Some(FrontendKey::PageUp),
                k if k == VK_NEXT.0 => Some(FrontendKey::PageDown),
                _ => None,
            };
            if let Some(key) = navigation {
                return Outcome::swallow(RouteAction::Frontend(event(key)));
            }
        }
        if modifiers.alt {
            if self.down[VK_RMENU.0 as usize]
                && self.down[VK_LCONTROL.0 as usize]
                && Self::is_typeable(key)
            {
                return Outcome::swallow(RouteAction::Queue(
                    self.stroke(key, scan, extended, modifiers, true, true),
                ));
            }
            return Outcome::pass();
        }
        if modifiers.ctrl {
            return Outcome::swallow(RouteAction::Queue(
                self.stroke(key, scan, extended, modifiers, true, false),
            ));
        }
        if Self::is_typeable(key) || [VK_BACK.0, VK_DELETE.0, VK_TAB.0].contains(&key) {
            return Outcome::swallow(RouteAction::Queue(
                self.stroke(key, scan, extended, modifiers, false, false),
            ));
        }
        Outcome::pass()
    }
}

#[derive(Clone, Copy)]
struct QueuedStroke {
    stroke: Stroke,
    at: Instant,
}

enum Signal {
    Key(KeyEvent),
    Type(QueuedStroke),
    WinVToggle,
    Dismiss,
    Timeout,
    Reset,
    Error(String),
}

static SIGNALS: OnceLock<Sender<(u32, Signal)>> = OnceLock::new();
static PANEL: AtomicIsize = AtomicIsize::new(0);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);
static ACTIVE_ID: AtomicU32 = AtomicU32::new(0);
static SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);
static FOCUS_TAKEN: AtomicBool = AtomicBool::new(false);
static SEARCH_FOCUSED: AtomicBool = AtomicBool::new(false);
static WIN_V_ENABLED: AtomicBool = AtomicBool::new(false);
static AVAILABLE: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicUsize = AtomicUsize::new(0);
static PENDING_SINCE: AtomicU32 = AtomicU32::new(0);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static MODS: AtomicU32 = AtomicU32::new(0);
static CAPS: AtomicBool = AtomicBool::new(false);
static RESET_GENERATION: AtomicU32 = AtomicU32::new(0);
static LAST_HIDDEN_KEPT: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static KEYS: RefCell<KeyState> = RefCell::new(KeyState::new(false));
}

fn send_signal(id: u32, signal: Signal) -> bool {
    SIGNALS
        .get()
        .is_some_and(|sender| sender.send((id, signal)).is_ok())
}

fn reset_keys(caps: bool) {
    KEYS.with(|cell| cell.borrow_mut().clear(caps));
    MODS.store(0, SeqCst);
    CAPS.store(caps, SeqCst);
}

fn reset_keys_from_system() {
    let caps = (unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1) != 0;
    reset_keys(caps);
    RESET_GENERATION.fetch_add(1, SeqCst);
    let _ = send_signal(ACTIVE_ID.load(SeqCst), Signal::Reset);
}

fn read_context(time: u32) -> RouteContext {
    let session_active = SESSION_ACTIVE.load(SeqCst);
    let pinned = crate::window::window_pinned();
    let foreground = super::win_focus::foreground();
    let panel = PANEL.load(SeqCst);
    let pending = PENDING.load(SeqCst) != 0;
    RouteContext {
        win_v_enabled: WIN_V_ENABLED.load(SeqCst),
        holding: crate::shortcuts::hold::active(),
        session_active,
        pinned,
        window_focused: session_active
            && !pinned
            && FOCUS_TAKEN.load(SeqCst)
            && foreground == panel
            && !pending,
        focus_taken: FOCUS_TAKEN.load(SeqCst),
        foreground,
        target: TARGET.load(SeqCst),
        panel,
        pending,
        pending_since: PENDING_SINCE.load(SeqCst),
        now_ms: time,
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

fn send_events(events: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) } as usize;
    if sent == events.len() {
        return Ok(());
    }
    for event in &events[sent..] {
        let key = unsafe { event.Anonymous.ki };
        if key.dwFlags.contains(KEYEVENTF_KEYUP)
            && events[..sent]
                .iter()
                .any(|previous| unsafe { previous.Anonymous.ki.wVk == key.wVk })
        {
            let _ = unsafe { SendInput(std::slice::from_ref(event), size_of::<INPUT>() as i32) };
        }
    }
    Err("SendInput did not send all events".into())
}

unsafe extern "system" fn on_keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        return CallNextHookEx(None, code, message, data);
    }
    let key = &*(data.0 as *const KBDLLHOOKSTRUCT);
    if key.flags.contains(LLKHF_INJECTED) || key.vkCode >= 256 {
        return CallNextHookEx(None, code, message, data);
    }
    let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let context = read_context(key.time);
    let (outcome, modifiers, caps) = KEYS.with(|cell| {
        let mut keys = cell.borrow_mut();
        let outcome = keys.handle(
            key.vkCode as u16,
            key.scanCode as u16,
            key.flags.contains(LLKHF_EXTENDED),
            down,
            &context,
        );
        (outcome, keys.modifier_bits(), keys.caps())
    });
    MODS.store(modifiers, SeqCst);
    CAPS.store(caps, SeqCst);
    let active_id = ACTIVE_ID.load(SeqCst);
    let closing = match outcome.action {
        RouteAction::Timeout => Some(Signal::Timeout),
        RouteAction::Dismiss => Some(Signal::Dismiss),
        _ => None,
    };
    if let Some(signal) = closing.filter(|_| active_id != 0) {
        let _ = send_signal(active_id, signal);
    }
    let mut swallow = outcome.swallow;
    if swallow {
        match outcome.action {
            RouteAction::WinVToggle => {
                mask_menu_key();
                let _ = send_signal(0, Signal::WinVToggle);
            }
            RouteAction::Frontend(event) => {
                if event.alt {
                    mask_menu_key();
                }
                if active_id != 0 {
                    let _ = send_signal(active_id, Signal::Key(event));
                }
            }
            RouteAction::Queue(stroke) => {
                if active_id == 0 || !SESSION_ACTIVE.load(SeqCst) {
                    swallow = false;
                } else {
                    if PENDING.fetch_add(1, SeqCst) == 0 {
                        PENDING_SINCE.store(key.time, SeqCst);
                    }
                    if !send_signal(
                        active_id,
                        Signal::Type(QueuedStroke {
                            stroke,
                            at: Instant::now(),
                        }),
                    ) {
                        consumed(1);
                        swallow = false;
                    }
                }
            }
            _ => {}
        }
    }
    if swallow {
        LRESULT(1)
    } else {
        CallNextHookEx(None, code, message, data)
    }
}

fn menu_key_held() -> bool {
    MODS.load(SeqCst) & (MOD_WIN | MOD_ALT) != 0
}

fn mask_menu_key() {
    let hook_thread = HOOK_THREAD.load(SeqCst);
    if unsafe { PostThreadMessageW(hook_thread, WM_MASK_MENU, WPARAM(0), LPARAM(0)) }.is_err() {
        let _ = send_signal(0, Signal::Error("Could not mask the menu key".into()));
    }
}

fn point_inside(x: i32, y: i32, rect: &windows::Win32::Foundation::RECT) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

fn mouse_dismisses(outside: bool, pinned: bool, session_active: bool, focus_taken: bool) -> bool {
    outside && session_active && !pinned && !focus_taken
}

fn foreground_dismisses(
    window: isize,
    target: isize,
    panel: isize,
    session_active: bool,
    pinned: bool,
    focus_taken: bool,
) -> bool {
    session_active && !pinned && !focus_taken && window != 0 && window != target && window != panel
}

fn window_contains_point(panel: isize, x: i32, y: i32) -> bool {
    if panel == 0 {
        return false;
    }
    let mut rect = windows::Win32::Foundation::RECT::default();
    if unsafe { GetWindowRect(super::win_focus::hwnd(panel), &mut rect) }.is_err() {
        return true;
    }
    point_inside(x, y, &rect)
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kind = message.0 as u32;
        if [
            WM_LBUTTONDOWN,
            WM_RBUTTONDOWN,
            WM_MBUTTONDOWN,
            WM_XBUTTONDOWN,
        ]
        .contains(&kind)
        {
            let mouse = &*(data.0 as *const MSLLHOOKSTRUCT);
            if (mouse.flags & LLMHF_INJECTED) == 0 {
                let panel = PANEL.load(SeqCst);
                let outside = !window_contains_point(panel, mouse.pt.x, mouse.pt.y);
                if mouse_dismisses(
                    outside,
                    crate::window::window_pinned(),
                    SESSION_ACTIVE.load(SeqCst),
                    FOCUS_TAKEN.load(SeqCst),
                ) {
                    let id = ACTIVE_ID.load(SeqCst);
                    if id != 0 {
                        let _ = send_signal(id, Signal::Dismiss);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, message, data)
}

pub fn foreground_window_changed(window: isize) {
    if foreground_dismisses(
        window,
        TARGET.load(SeqCst),
        PANEL.load(SeqCst),
        SESSION_ACTIVE.load(SeqCst),
        crate::window::window_pinned(),
        FOCUS_TAKEN.load(SeqCst),
    ) {
        let id = ACTIVE_ID.load(SeqCst);
        if id != 0 {
            let _ = send_signal(id, Signal::Dismiss);
        }
    }
}

unsafe extern "system" fn session_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_WTSSESSION_CHANGE => reset_keys_from_system(),
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            if [PBT_APMSUSPEND, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND].contains(&event) {
                reset_keys_from_system();
            }
        }
        _ => {}
    }
    DefWindowProcW(window, message, wparam, lparam)
}

fn create_session_window(module: HMODULE) -> Option<HWND> {
    let class: Vec<u16> = "ClipLeafQuickBarInput"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let class_name = PCWSTR(class.as_ptr());
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(session_window_proc),
        hInstance: windows::Win32::Foundation::HINSTANCE::from(module),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        if RegisterClassW(&window_class) == 0 {
            log::error!(
                "Could not register QuickBar session window class: {}",
                windows::core::Error::from_win32()
            );
            return None;
        }
        let window = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            class_name,
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND::default(),
            HMENU::default(),
            windows::Win32::Foundation::HINSTANCE::from(module),
            None,
        ) {
            Ok(window) => window,
            Err(error) => {
                log::error!("Could not create QuickBar session window: {error}");
                return None;
            }
        };
        if let Err(error) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            log::error!("Could not register QuickBar session notifications: {error}");
        }
        Some(window)
    }
}

fn hook_thread(started: Sender<Result<(), String>>) {
    unsafe {
        HOOK_THREAD.store(GetCurrentThreadId(), SeqCst);
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(error) => {
                let _ = started.send(Err(format!(
                    "Could not access the application module: {error}"
                )));
                return;
            }
        };
        let keyboard = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_keyboard), module, 0) {
            Ok(hook) => hook,
            Err(error) => {
                let _ = started.send(Err(format!("Could not install keyboard hook: {error}")));
                return;
            }
        };
        let caps = (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0;
        reset_keys(caps);
        let _session_window = create_session_window(module);
        let _ = started.send(Ok(()));
        let mut mouse_hook: Option<HHOOK> = None;
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0).0;
            if result <= 0 {
                if result == -1 {
                    log::error!(
                        "QuickBar hook message loop failed: {}",
                        windows::core::Error::from_win32()
                    );
                }
                break;
            }
            match message.message {
                WM_MASK_MENU => {
                    let mask = VIRTUAL_KEY(0xE8);
                    if menu_key_held() && send_events(&pair(mask, 0, false, MASK_TAG)).is_err() {
                        let _ = send_signal(0, Signal::Error("Could not mask the menu key".into()));
                    }
                }
                WM_SET_MOUSE_HOOK => {
                    let enable = message.wParam.0 != 0;
                    if enable && mouse_hook.is_none() {
                        match SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0) {
                            Ok(hook) => mouse_hook = Some(hook),
                            Err(error) => {
                                let _ = send_signal(
                                    0,
                                    Signal::Error(format!("Could not install mouse hook: {error}")),
                                );
                            }
                        }
                    } else if !enable {
                        if let Some(hook) = mouse_hook.take() {
                            if let Err(error) = UnhookWindowsHookEx(hook) {
                                let _ = send_signal(
                                    0,
                                    Signal::Error(format!("Could not remove mouse hook: {error}")),
                                );
                            }
                        }
                    }
                }
                _ => {
                    DispatchMessageW(&message);
                }
            }
        }
        if let Some(hook) = mouse_hook.take() {
            let _ = UnhookWindowsHookEx(hook);
        }
        if let Err(error) = UnhookWindowsHookEx(keyboard) {
            log::error!("Could not remove QuickBar keyboard hook: {error}");
        }
    }
}

pub fn install(app: &AppHandle, panel: isize, win_v_enabled: bool) -> Result<(), String> {
    PANEL.store(panel, SeqCst);
    WIN_V_ENABLED.store(win_v_enabled, SeqCst);
    let (sender, receiver) = mpsc::channel();
    SIGNALS
        .set(sender)
        .map_err(|_| "QuickBar keyboard hook already installed".to_string())?;
    let (started, start_receiver) = mpsc::channel();
    thread::spawn(move || hook_thread(started));
    match start_receiver.recv() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(error),
        Err(_) => return Err("QuickBar hook thread stopped during startup".into()),
    }
    let handle = app.clone();
    thread::spawn(move || handle_signals(handle, receiver));
    AVAILABLE.store(true, SeqCst);
    Ok(())
}

pub fn available() -> bool {
    AVAILABLE.load(SeqCst)
}

pub fn set_win_v_enabled(enabled: bool) {
    WIN_V_ENABLED.store(enabled, SeqCst);
}

pub fn begin_session(target: isize) {
    let mut id = NEXT_ID.fetch_add(1, SeqCst);
    if id == 0 {
        id = NEXT_ID.fetch_add(1, SeqCst);
    }
    TARGET.store(target, SeqCst);
    ACTIVE_ID.store(id, SeqCst);
    FOCUS_TAKEN.store(false, SeqCst);
    SEARCH_FOCUSED.store(false, SeqCst);
    PENDING.store(0, SeqCst);
    PENDING_SINCE.store(0, SeqCst);
    LAST_HIDDEN_KEPT.store(0, SeqCst);
    SESSION_ACTIVE.store(true, SeqCst);
    request_mouse_hook(true);
}

pub fn direct_show() {
    SESSION_ACTIVE.store(false, SeqCst);
    ACTIVE_ID.store(0, SeqCst);
    FOCUS_TAKEN.store(false, SeqCst);
    SEARCH_FOCUSED.store(false, SeqCst);
    PENDING.store(0, SeqCst);
    PENDING_SINCE.store(0, SeqCst);
    LAST_HIDDEN_KEPT.store(0, SeqCst);
    request_mouse_hook(false);
}

pub fn end_session(keep_target: bool) {
    let target = TARGET.load(SeqCst);
    let was_active = SESSION_ACTIVE.load(SeqCst);
    let kept = keep_target
        && was_active
        && !FOCUS_TAKEN.load(SeqCst)
        && target != 0
        && super::win_focus::foreground() == target;
    if was_active {
        LAST_HIDDEN_KEPT.store(if kept { target } else { 0 }, SeqCst);
    }
    SESSION_ACTIVE.store(false, SeqCst);
    ACTIVE_ID.store(0, SeqCst);
    FOCUS_TAKEN.store(false, SeqCst);
    SEARCH_FOCUSED.store(false, SeqCst);
    PENDING.store(0, SeqCst);
    PENDING_SINCE.store(0, SeqCst);
    request_mouse_hook(false);
}

pub fn mark_focus_taken() {
    if SESSION_ACTIVE.load(SeqCst) && super::win_focus::foreground() == PANEL.load(SeqCst) {
        FOCUS_TAKEN.store(true, SeqCst);
        request_mouse_hook(false);
    }
}

pub fn focus_taken() -> bool {
    FOCUS_TAKEN.load(SeqCst)
}

pub fn session_active() -> bool {
    SESSION_ACTIVE.load(SeqCst)
}

pub fn search_focus(focused: bool) {
    if SESSION_ACTIVE.load(SeqCst) {
        SEARCH_FOCUSED.store(focused, SeqCst);
    }
}

pub fn take_last_hidden_kept(foreground: Option<isize>) -> bool {
    let target = LAST_HIDDEN_KEPT.swap(0, SeqCst);
    target != 0 && foreground == Some(target)
}

fn request_mouse_hook(enable: bool) {
    let hook_thread = HOOK_THREAD.load(SeqCst);
    if hook_thread == 0 {
        return;
    }
    if let Err(error) = unsafe {
        PostThreadMessageW(
            hook_thread,
            WM_SET_MOUSE_HOOK,
            WPARAM(if enable { 1 } else { 0 }),
            LPARAM(0),
        )
    } {
        log::error!("Could not update QuickBar mouse hook: {error}");
    }
}

fn consumed(count: usize) {
    let _ = PENDING.fetch_update(SeqCst, SeqCst, |current| {
        Some(current.saturating_sub(count))
    });
}

fn active(id: u32) -> bool {
    id != 0 && SESSION_ACTIVE.load(SeqCst) && ACTIVE_ID.load(SeqCst) == id
}

fn search_ready() -> bool {
    SESSION_ACTIVE.load(SeqCst)
        && FOCUS_TAKEN.load(SeqCst)
        && SEARCH_FOCUSED.load(SeqCst)
        && super::win_focus::panel_has_focus(PANEL.load(SeqCst))
}

fn emit_key(app: &AppHandle, event: KeyEvent) -> Result<(), String> {
    let key = match event.key {
        FrontendKey::ArrowUp => "ArrowUp".to_string(),
        FrontendKey::ArrowDown => "ArrowDown".to_string(),
        FrontendKey::ArrowLeft => "ArrowLeft".to_string(),
        FrontendKey::ArrowRight => "ArrowRight".to_string(),
        FrontendKey::Home => "Home".to_string(),
        FrontendKey::End => "End".to_string(),
        FrontendKey::PageUp => "PageUp".to_string(),
        FrontendKey::PageDown => "PageDown".to_string(),
        FrontendKey::Enter => "Enter".to_string(),
        FrontendKey::Escape => "Escape".to_string(),
        FrontendKey::Digit(digit) => digit.to_string(),
    };
    app.emit_to(
        crate::window::QUICKBAR_WINDOW_LABEL,
        "quickbar-key",
        serde_json::json!({
            "key": key,
            "ctrlKey": event.ctrl,
            "altKey": event.alt,
            "shiftKey": event.shift,
            "repeat": event.repeat,
        }),
    )
    .map_err(|error| error.to_string())
}

fn dismiss_quickbar(app: &AppHandle) -> Result<(), String> {
    let app_for_action = app.clone();
    crate::window::run_action_on_main_thread(app, "hide_quickbar_from_input", move || {
        crate::window::hide_quickbar_from_input(&app_for_action)
    })
}

fn toggle_win_v(app: &AppHandle) {
    let app_for_action = app.clone();
    if let Err(error) = crate::window::run_action_on_main_thread(app, "win_v_quickbar", move || {
        let (foreground_store, panel_store) = {
            let state = app_for_action.state::<crate::AppState>();
            (
                state.quickbar_foreground_window.clone(),
                state.quickbar_panel.clone(),
            )
        };
        crate::shortcuts::hold::press(
            &app_for_action,
            &foreground_store,
            &panel_store,
            tauri_plugin_global_shortcut::Modifiers::SUPER,
        )
    }) {
        log::error!("Failed to toggle QuickBar with Win+V: {error}");
    }
}

fn replay(
    id: u32,
    batch: &[QueuedStroke],
    started: Instant,
    generation: u32,
) -> Result<(), String> {
    let tag = REPLAY_TAG | (id as usize & 0xffff);
    loop {
        if !active(id) {
            return Err("QuickBar input session ended".into());
        }
        if RESET_GENERATION.load(SeqCst) != generation {
            return Err("QuickBar input state was reset".into());
        }
        if started.elapsed() >= TIMEOUT {
            return Err("Timed out waiting to replay QuickBar keys".into());
        }
        let modifiers = MODS.load(SeqCst);
        let ready = |bit, wanted: fn(&Stroke) -> bool| {
            modifiers & bit == 0 || batch.iter().all(|queued| wanted(&queued.stroke))
        };
        if modifiers & MOD_WIN == 0
            && ready(MOD_ALT, |stroke| stroke.alt)
            && ready(MOD_SHIFT, |stroke| stroke.shift)
            && ready(MOD_CTRL, |stroke| stroke.ctrl)
        {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let held = MODS.load(SeqCst);
    let current_caps = CAPS.load(SeqCst);
    let mut events = Vec::with_capacity(batch.len() * 8);
    for queued in batch {
        let stroke = queued.stroke;
        if stroke.caps != current_caps {
            return Err("CapsLock changed before QuickBar replay".into());
        }
        let keys = pair(VIRTUAL_KEY(stroke.key), stroke.scan, stroke.extended, tag);
        let mut modifiers_down = Vec::new();
        let mut modifiers_up = Vec::new();
        if stroke.ctrl && held & MOD_CTRL == 0 {
            let [down, up] = pair(VK_LCONTROL, 0x1d, false, tag);
            modifiers_down.push(down);
            modifiers_up.push(up);
        }
        if stroke.alt && held & MOD_ALT == 0 {
            let [down, up] = pair(VK_RMENU, 0x38, true, tag);
            modifiers_down.push(down);
            modifiers_up.push(up);
        }
        if stroke.shift && held & MOD_SHIFT == 0 {
            let [down, up] = pair(VK_LSHIFT, 0x2a, false, tag);
            modifiers_down.push(down);
            modifiers_up.push(up);
        }
        events.extend(modifiers_down);
        events.extend(keys);
        events.extend(modifiers_up.into_iter().rev());
    }
    if !active(id) || RESET_GENERATION.load(SeqCst) != generation {
        return Err("QuickBar input session ended".into());
    }
    if !search_ready() {
        return Err("QuickBar search lost focus before replay".into());
    }
    if started.elapsed() >= TIMEOUT {
        return Err("Timed out before QuickBar replay".into());
    }
    send_events(&events)
}

fn handle_typing(app: &AppHandle, id: u32, batch: &[QueuedStroke]) -> Result<(), String> {
    let started = batch[0].at;
    if started.elapsed() >= TIMEOUT {
        return Err("Timed out waiting for QuickBar focus".into());
    }
    let generation = RESET_GENERATION.load(SeqCst);
    let app_for_action = app.clone();
    crate::window::run_action_on_main_thread(app, "focus_quickbar_for_input", move || {
        crate::window::activate_quickbar_for_input(&app_for_action, true)
    })?;
    loop {
        if !active(id) {
            return Err("QuickBar input session ended".into());
        }
        if RESET_GENERATION.load(SeqCst) != generation {
            return Err("QuickBar input state was reset".into());
        }
        if started.elapsed() >= TIMEOUT {
            return Err("Timed out waiting for QuickBar search focus".into());
        }
        if search_ready() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    replay(id, batch, started, generation)
}

fn handle_signals(app: AppHandle, receiver: mpsc::Receiver<(u32, Signal)>) {
    let mut deferred: Option<(u32, Signal)> = None;
    while let Some((id, signal)) = deferred.take().or_else(|| receiver.recv().ok()) {
        match signal {
            Signal::Error(message) => log::error!("QuickBar input hook: {message}"),
            Signal::Reset => {
                PENDING.store(0, SeqCst);
                PENDING_SINCE.store(0, SeqCst);
                SEARCH_FOCUSED.store(false, SeqCst);
            }
            Signal::Dismiss => {
                if active(id) {
                    if let Err(error) = dismiss_quickbar(&app) {
                        log::error!("Failed to hide QuickBar: {error}");
                    }
                }
            }
            Signal::Timeout => {
                if active(id) {
                    log::error!("QuickBar stopped intercepting keys after timeout");
                    if let Err(error) = dismiss_quickbar(&app) {
                        log::error!("Failed to hide QuickBar: {error}");
                    }
                }
            }
            Signal::WinVToggle => toggle_win_v(&app),
            Signal::Key(event) => {
                if active(id) {
                    if let Err(error) = emit_key(&app, event) {
                        log::error!("Failed to forward QuickBar key: {error}");
                    }
                }
            }
            Signal::Type(first) => {
                if !active(id) {
                    continue;
                }
                let mut batch = vec![first];
                for next in receiver.try_iter() {
                    match next {
                        (next_id, Signal::Type(stroke)) if next_id == id => batch.push(stroke),
                        other => {
                            deferred = Some(other);
                            break;
                        }
                    }
                }
                let count = batch.len();
                if let Err(error) = handle_typing(&app, id, &batch) {
                    log::error!("QuickBar input replay failed: {error}");
                    if active(id) {
                        if let Err(hide_error) = dismiss_quickbar(&app) {
                            log::error!("Failed to hide QuickBar: {hide_error}");
                        }
                    }
                }
                if active(id) {
                    consumed(count);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_OEM_1;

    fn base_context() -> RouteContext {
        RouteContext {
            win_v_enabled: false,
            holding: false,
            session_active: true,
            pinned: false,
            window_focused: false,
            focus_taken: false,
            foreground: 20,
            target: 20,
            panel: 10,
            pending: false,
            pending_since: 0,
            now_ms: 500,
        }
    }

    fn press(state: &mut KeyState, key: u16, context: &RouteContext) -> Outcome {
        state.handle(key, 0, false, true, context)
    }

    fn release(state: &mut KeyState, key: u16, context: &RouteContext) -> Outcome {
        state.handle(key, 0, false, false, context)
    }

    fn stroke(key: u16, modifiers: Modifiers, ctrl: bool, alt: bool) -> Stroke {
        Stroke {
            key,
            scan: 0,
            extended: false,
            shift: modifiers.shift,
            ctrl,
            alt,
            caps: false,
        }
    }

    #[test]
    fn navigation_enter_escape_and_slots_emit_without_focus() {
        let context = base_context();
        for (key, expected) in [
            (VK_UP.0, FrontendKey::ArrowUp),
            (VK_DOWN.0, FrontendKey::ArrowDown),
            (VK_LEFT.0, FrontendKey::ArrowLeft),
            (VK_RIGHT.0, FrontendKey::ArrowRight),
            (VK_HOME.0, FrontendKey::Home),
            (VK_END.0, FrontendKey::End),
            (VK_PRIOR.0, FrontendKey::PageUp),
            (VK_NEXT.0, FrontendKey::PageDown),
            (VK_RETURN.0, FrontendKey::Enter),
            (VK_ESCAPE.0, FrontendKey::Escape),
        ] {
            let mut state = KeyState::new(false);
            let down = press(&mut state, key, &context);
            assert!(down.swallow);
            assert_eq!(
                down.action,
                RouteAction::Frontend(KeyEvent {
                    key: expected,
                    ctrl: false,
                    alt: false,
                    shift: false,
                    repeat: false,
                })
            );
            let up = release(&mut state, key, &context);
            assert!(up.swallow);
            assert_eq!(up.action, RouteAction::None);
        }
        for digit in 1..=9u16 {
            let mut state = KeyState::new(false);
            press(&mut state, VK_LCONTROL.0, &context);
            let down = press(&mut state, VK_0.0 + digit, &context);
            assert!(down.swallow);
            assert_eq!(
                down.action,
                RouteAction::Frontend(KeyEvent {
                    key: FrontendKey::Digit(digit as u8),
                    ctrl: true,
                    alt: false,
                    shift: false,
                    repeat: false,
                })
            );
            let up = release(&mut state, VK_0.0 + digit, &context);
            assert!(up.swallow);
        }
    }

    #[test]
    fn enter_keeps_ctrl_alt_and_shift_and_arrows_keep_modifiers() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LCONTROL.0, &context);
        let ctrl_enter = press(&mut state, VK_RETURN.0, &context);
        assert_eq!(
            ctrl_enter.action,
            RouteAction::Frontend(KeyEvent {
                key: FrontendKey::Enter,
                ctrl: true,
                alt: false,
                shift: false,
                repeat: false,
            })
        );
        release(&mut state, VK_RETURN.0, &context);
        release(&mut state, VK_LCONTROL.0, &context);
        press(&mut state, VK_LMENU.0, &context);
        let alt_enter = press(&mut state, VK_RETURN.0, &context);
        assert_eq!(
            alt_enter.action,
            RouteAction::Frontend(KeyEvent {
                key: FrontendKey::Enter,
                ctrl: false,
                alt: true,
                shift: false,
                repeat: false,
            })
        );
        release(&mut state, VK_RETURN.0, &context);
        release(&mut state, VK_LMENU.0, &context);
        press(&mut state, VK_LSHIFT.0, &context);
        let shift_down = press(&mut state, VK_DOWN.0, &context);
        assert_eq!(
            shift_down.action,
            RouteAction::Frontend(KeyEvent {
                key: FrontendKey::ArrowDown,
                ctrl: false,
                alt: false,
                shift: true,
                repeat: false,
            })
        );
    }

    #[test]
    fn typing_tab_backspace_symbols_and_other_ctrl_queue() {
        let context = base_context();
        let modifiers = Modifiers {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
        };
        for key in [
            VK_A.0,
            VK_Z.0,
            VK_0.0,
            VK_9.0,
            VK_SPACE.0,
            VK_TAB.0,
            VK_BACK.0,
            VK_DELETE.0,
            VK_OEM_102.0,
            VK_OEM_1.0,
            0x6f,
            0xdb,
        ] {
            let mut state = KeyState::new(false);
            let down = press(&mut state, key, &context);
            assert!(down.swallow, "key {key:#x}");
            assert_eq!(
                down.action,
                RouteAction::Queue(stroke(key, modifiers, false, false)),
                "key {key:#x}"
            );
            let up = release(&mut state, key, &context);
            assert!(up.swallow, "key {key:#x}");
        }
        let mut state = KeyState::new(false);
        press(&mut state, VK_LCONTROL.0, &context);
        let down = press(&mut state, VK_Z.0, &context);
        assert_eq!(
            down.action,
            RouteAction::Queue(Stroke {
                key: VK_Z.0,
                scan: 0,
                extended: false,
                shift: false,
                ctrl: true,
                alt: false,
                caps: false,
            })
        );
        let up = release(&mut state, VK_Z.0, &context);
        assert!(up.swallow);
    }

    #[test]
    fn shift_delete_queues_with_extended_flag_and_repeats() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LSHIFT.0, &context);
        let delete = state.handle(VK_DELETE.0, 0x53, true, true, &context);
        assert_eq!(
            delete,
            Outcome::swallow(RouteAction::Queue(Stroke {
                key: VK_DELETE.0,
                scan: 0x53,
                extended: true,
                shift: true,
                ctrl: false,
                alt: false,
                caps: false,
            }))
        );
        assert_eq!(
            state.handle(VK_DELETE.0, 0x53, true, true, &context),
            delete
        );
        assert!(release(&mut state, VK_DELETE.0, &context).swallow);
    }

    #[test]
    fn altgr_queues_characters_only() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LCONTROL.0, &context);
        press(&mut state, VK_RMENU.0, &context);
        for key in [VK_A.0, VK_1.0, VK_OEM_1.0] {
            let expected = stroke(key, state.modifiers(), true, true);
            assert_eq!(
                press(&mut state, key, &context),
                Outcome::swallow(RouteAction::Queue(expected))
            );
            assert!(release(&mut state, key, &context).swallow);
        }
        assert_eq!(press(&mut state, 0x70, &context), Outcome::pass());
        assert!(!release(&mut state, VK_RMENU.0, &context).swallow);
        assert!(!release(&mut state, VK_LCONTROL.0, &context).swallow);
        assert_eq!(state.modifier_bits(), 0);
    }

    #[test]
    fn function_keys_and_ordinary_alt_combinations_pass_through() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LMENU.0, &context);
        let alt_a = press(&mut state, VK_A.0, &context);
        assert!(!alt_a.swallow);
        assert_eq!(alt_a.action, RouteAction::None);
        press(&mut state, VK_LCONTROL.0, &context);
        assert_eq!(press(&mut state, VK_Z.0, &context), Outcome::pass());
        let mut state = KeyState::new(false);
        press(&mut state, VK_RMENU.0, &context);
        assert_eq!(press(&mut state, VK_A.0, &context), Outcome::pass());
        let mut state = KeyState::new(false);
        let f1 = press(&mut state, 0x70, &context);
        assert!(!f1.swallow);
        assert_eq!(f1.action, RouteAction::None);
    }

    #[test]
    fn release_events_follow_swallowed_keys_only() {
        let context = base_context();
        let mut state = KeyState::new(false);
        assert!(!press(&mut state, 0x70, &context).swallow);
        assert!(!release(&mut state, 0x70, &context).swallow);
        let down = press(&mut state, VK_A.0, &context);
        assert!(down.swallow);
        let up = release(&mut state, VK_A.0, &context);
        assert!(up.swallow);
        assert_eq!(up.action, RouteAction::None);
        assert!(!release(&mut state, VK_A.0, &context).swallow);
    }

    #[test]
    fn shift_and_capslock_are_recorded_from_hook_keys() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LSHIFT.0, &context);
        let shifted = press(&mut state, VK_A.0, &context);
        let RouteAction::Queue(stroke) = shifted.action else {
            panic!("expected queued stroke");
        };
        assert!(stroke.shift);
        assert!(!stroke.caps);
        release(&mut state, VK_A.0, &context);
        release(&mut state, VK_LSHIFT.0, &context);
        let unshifted = press(&mut state, VK_A.0, &context);
        let RouteAction::Queue(stroke) = unshifted.action else {
            panic!("expected queued stroke");
        };
        assert!(!stroke.shift);
        release(&mut state, VK_A.0, &context);
        let caps_down = press(&mut state, VK_CAPITAL.0, &context);
        assert_eq!(caps_down.action, RouteAction::None);
        assert!(!caps_down.swallow);
        let upper = press(&mut state, VK_A.0, &context);
        let RouteAction::Queue(stroke) = upper.action else {
            panic!("expected queued stroke");
        };
        assert!(stroke.caps);
        assert!(state.modifier_bits() & MOD_SHIFT == 0);
    }

    #[test]
    fn timeout_stops_intercepting_after_one_second() {
        let mut context = base_context();
        context.pending = true;
        context.pending_since = 100;
        let mut state = KeyState::new(false);
        context.now_ms = 1099;
        let before = press(&mut state, VK_A.0, &context);
        assert!(matches!(before.action, RouteAction::Queue(_)));
        assert!(before.swallow);
        release(&mut state, VK_A.0, &context);
        context.now_ms = 1100;
        let timeout = press(&mut state, VK_A.0, &context);
        assert_eq!(
            timeout,
            Outcome {
                swallow: false,
                action: RouteAction::Timeout
            }
        );
        release(&mut state, VK_A.0, &context);
        let escape = press(&mut state, VK_ESCAPE.0, &context);
        assert_eq!(
            escape,
            Outcome {
                swallow: true,
                action: RouteAction::Timeout
            }
        );
    }

    #[test]
    fn pinned_window_and_mouse_dismiss_rules_respect_keep_open() {
        let mut context = base_context();
        context.pinned = true;
        let mut state = KeyState::new(false);
        let key = press(&mut state, VK_A.0, &context);
        assert!(!key.swallow);
        assert_eq!(key.action, RouteAction::None);
        assert!(!mouse_dismisses(true, true, true, false));
        assert!(!foreground_dismisses(30, 20, 10, true, true, false));
        assert!(mouse_dismisses(true, false, true, false));
        assert!(mouse_dismisses(true, false, true, false));
        assert!(!mouse_dismisses(false, false, true, false));
        assert!(foreground_dismisses(30, 20, 10, true, false, false));
        assert!(!foreground_dismisses(20, 20, 10, true, false, false));
        assert!(!foreground_dismisses(10, 20, 10, true, false, false));
        assert!(!foreground_dismisses(0, 20, 10, true, false, false));
        assert!(!foreground_dismisses(30, 20, 10, false, false, false));
    }

    #[test]
    fn holding_a_custom_windows_shortcut_routes_navigation_without_win_v() {
        let mut context = base_context();
        context.holding = true;
        let mut state = KeyState::new(false);
        press(&mut state, VK_LWIN.0, &context);
        press(&mut state, VK_LCONTROL.0, &context);
        assert!(matches!(
            press(&mut state, VK_DOWN.0, &context).action,
            RouteAction::Frontend(_)
        ));
        assert!(!press(&mut state, VK_V.0, &context).swallow);
    }

    #[test]
    fn win_v_toggles_only_when_enabled_and_unmodified() {
        let mut context = base_context();
        context.win_v_enabled = true;
        context.session_active = false;
        let mut state = KeyState::new(false);
        press(&mut state, VK_LWIN.0, &context);
        let open = press(&mut state, VK_V.0, &context);
        assert_eq!(open, Outcome::swallow(RouteAction::WinVToggle));
        let up = release(&mut state, VK_V.0, &context);
        assert!(up.swallow);
        let win_up = release(&mut state, VK_LWIN.0, &context);
        assert!(!win_up.swallow);
        let plain_v = press(&mut state, VK_V.0, &context);
        assert!(!plain_v.swallow);
        assert_eq!(plain_v.action, RouteAction::None);
        let mut state = KeyState::new(false);
        press(&mut state, VK_LWIN.0, &context);
        press(&mut state, VK_LCONTROL.0, &context);
        let ctrl_v = press(&mut state, VK_V.0, &context);
        assert!(!ctrl_v.swallow);
        assert_eq!(ctrl_v.action, RouteAction::None);
        let mut context = base_context();
        context.win_v_enabled = false;
        let mut state = KeyState::new(false);
        press(&mut state, VK_LWIN.0, &context);
        let win_v = press(&mut state, VK_V.0, &context);
        assert!(!win_v.swallow);
        assert_eq!(win_v.action, RouteAction::None);
    }

    #[test]
    fn focused_window_passes_typing_and_restores_auto_repeat() {
        let mut context = base_context();
        let mut state = KeyState::new(false);
        let queued = press(&mut state, VK_A.0, &context);
        assert!(queued.swallow);
        assert!(matches!(queued.action, RouteAction::Queue(_)));
        context.window_focused = true;
        let repeated = press(&mut state, VK_A.0, &context);
        assert!(!repeated.swallow);
        assert_eq!(repeated.action, RouteAction::None);
        let up = release(&mut state, VK_A.0, &context);
        assert!(!up.swallow);
        let next = press(&mut state, VK_A.0, &context);
        assert!(!next.swallow);
        assert_eq!(next.action, RouteAction::None);
        release(&mut state, VK_A.0, &context);
        context.window_focused = false;
        context.focus_taken = true;
        context.foreground = 20;
        let taken = press(&mut state, VK_A.0, &context);
        assert!(!taken.swallow);
        assert_eq!(taken.action, RouteAction::None);
    }

    #[test]
    fn keys_held_before_opening_keep_going_to_the_target() {
        let mut context = base_context();
        context.session_active = false;
        let mut state = KeyState::new(false);
        press(&mut state, VK_LCONTROL.0, &context);
        press(&mut state, VK_LSHIFT.0, &context);
        assert_eq!(press(&mut state, VK_V.0, &context), Outcome::pass());
        context.session_active = true;
        assert_eq!(press(&mut state, VK_V.0, &context), Outcome::pass());
        assert_eq!(release(&mut state, VK_V.0, &context), Outcome::pass());
        assert!(press(&mut state, VK_V.0, &context).swallow);
    }

    #[test]
    fn clearing_state_forgets_held_keys_and_swallow_flags() {
        let context = base_context();
        let mut state = KeyState::new(false);
        press(&mut state, VK_LSHIFT.0, &context);
        assert!(press(&mut state, VK_A.0, &context).swallow);
        state.clear(true);
        assert!(state.caps());
        assert_eq!(state.modifier_bits(), 0);
        let up = release(&mut state, VK_A.0, &context);
        assert!(!up.swallow);
        let up_shift = release(&mut state, VK_LSHIFT.0, &context);
        assert!(!up_shift.swallow);
    }
}
