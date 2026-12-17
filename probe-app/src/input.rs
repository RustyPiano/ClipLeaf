use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Signal {
    Toggle,
    Typing,
    Move(i32),
    Enter,
    Escape,
    Pick(usize),
}

pub static WIN_V_ENABLED: AtomicBool = AtomicBool::new(true);
pub static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
pub static PANEL_FOCUSED: AtomicBool = AtomicBool::new(false);
static SWALLOWED: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static QUEUE: Mutex<Vec<(u16, u16)>> = Mutex::new(Vec::new());
static SIGNALS: OnceLock<Sender<Signal>> = OnceLock::new();
const OWN_INPUT: usize = 0xC11F;
const UNASSIGNED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

pub fn install(signals: Sender<Signal>) {
    let _ = SIGNALS.set(signals);
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(None).expect("module handle");
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_keyboard), module, 0);
        hook.expect("keyboard hook");
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    });
}

unsafe extern "system" fn on_keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = &*(data.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if key.dwExtraInfo != OWN_INPUT && swallow(key.vkCode as u16, key.scanCode as u16, down) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, message, data)
}

fn swallow(key: u16, scan: u16, down: bool) -> bool {
    let held_back = &SWALLOWED[(key & 0xFF) as usize];
    if !down {
        return held_back.swap(false, SeqCst);
    }
    let repeated = held_back.load(SeqCst);
    let swallowed = on_key_down(VIRTUAL_KEY(key), scan, repeated);
    if swallowed {
        held_back.store(true, SeqCst);
    }
    swallowed
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn signal(signal: Signal) -> bool {
    if let Some(signals) = SIGNALS.get() {
        let _ = signals.send(signal);
    }
    true
}

fn on_key_down(key: VIRTUAL_KEY, scan: u16, repeated: bool) -> bool {
    let windows_held = held(VK_LWIN) || held(VK_RWIN);
    if windows_held && key == VK_V && WIN_V_ENABLED.load(SeqCst) {
        if !repeated {
            send_keys(&[(UNASSIGNED_KEY.0, 0)]);
            signal(Signal::Toggle);
        }
        return true;
    }
    if !PANEL_OPEN.load(SeqCst) || PANEL_FOCUSED.load(SeqCst) || windows_held || held(VK_MENU) {
        return false;
    }
    if held(VK_CONTROL) {
        return match key.0 {
            0x31..=0x39 => signal(Signal::Pick((key.0 - 0x31) as usize)),
            _ => false,
        };
    }
    match key {
        VK_UP => signal(Signal::Move(-1)),
        VK_DOWN => signal(Signal::Move(1)),
        VK_RETURN => signal(Signal::Enter),
        VK_ESCAPE => signal(Signal::Escape),
        _ if types_text(key) => {
            let mut queue = QUEUE.lock().unwrap();
            queue.push((key.0, scan));
            if queue.len() == 1 {
                signal(Signal::Typing);
            }
            true
        }
        _ => false,
    }
}

fn types_text(key: VIRTUAL_KEY) -> bool {
    key == VK_SPACE || key == VK_BACK || matches!(key.0, 0x30..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDF)
}

pub fn replay_typing() -> String {
    let mut typed = String::new();
    loop {
        let batch = {
            let mut queue = QUEUE.lock().unwrap();
            if queue.is_empty() {
                PANEL_FOCUSED.store(true, SeqCst);
                return typed;
            }
            std::mem::take(&mut *queue)
        };
        typed.extend(
            batch
                .iter()
                .map(|(key, _)| char::from(*key as u8).to_ascii_lowercase()),
        );
        send_keys(&batch);
    }
}

pub fn forget_typing() {
    QUEUE.lock().unwrap().clear();
}

fn key_event(key: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    }
}

fn send_keys(keys: &[(u16, u16)]) {
    let events: Vec<INPUT> = keys
        .iter()
        .flat_map(|&(key, scan)| {
            [
                key_event(key, scan, KEYBD_EVENT_FLAGS(0)),
                key_event(key, scan, KEYEVENTF_KEYUP),
            ]
        })
        .collect();
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

pub fn send_paste() {
    let events = [
        key_event(VK_CONTROL.0, 0, KEYBD_EVENT_FLAGS(0)),
        key_event(VK_V.0, 0, KEYBD_EVENT_FLAGS(0)),
        key_event(VK_V.0, 0, KEYEVENTF_KEYUP),
        key_event(VK_CONTROL.0, 0, KEYEVENTF_KEYUP),
    ];
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}
