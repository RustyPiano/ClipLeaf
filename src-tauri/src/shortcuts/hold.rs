use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::Modifiers;

use crate::window::{self, ForegroundWindowStore, QuickBarPanel, QuickBarPanelStore};

static ACTIVE: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst) != 0
}

pub fn cancel() {
    ACTIVE.store(0, Ordering::SeqCst);
}

fn signal(app: &AppHandle, phase: &str, id: u64) -> Result<(), String> {
    app.emit_to(window::QUICKBAR_WINDOW_LABEL, "quickbar-hold", (phase, id))
        .map_err(|e| e.to_string())
}

pub fn press(
    app: &AppHandle,
    foreground: &ForegroundWindowStore,
    panel: &QuickBarPanelStore,
    modifiers: Modifiers,
) -> Result<(), String> {
    let active = ACTIVE.load(Ordering::SeqCst);
    if active != 0 {
        return signal(app, "next", active);
    }
    window::toggle_quickbar_with_panel(app, foreground, panel, QuickBarPanel::Recent)?;
    let keys = modifiers & (Modifiers::SUPER | Modifiers::CONTROL | Modifiers::ALT);
    if keys.is_empty()
        || !app
            .state::<crate::AppState>()
            .settings
            .get()
            .onboarding_completed
        || !window::get_window(app, window::QUICKBAR_WINDOW_LABEL)?
            .is_visible()
            .map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    signal(app, "start", id)?;
    ACTIVE.store(id, Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let released = wait_for_release(keys, id);
        if ACTIVE
            .compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let phase = match released {
            Ok(()) => "release",
            Err(error) => {
                log::warn!("Failed to read shortcut modifiers: {error}");
                "cancel"
            }
        };
        if let Err(error) = signal(&app, phase, id) {
            log::error!("Failed to finish QuickBar shortcut: {error}");
        }
    });
    Ok(())
}

fn wait_for_release(keys: Modifiers, id: u64) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let display = x11rb::connect(None).map_err(|error| error.to_string())?;
    #[cfg(target_os = "linux")]
    let held = || -> Result<bool, String> {
        use x11rb::protocol::xproto::KeyButMask as Mask;
        let mask = crate::paste::key_mask(&display)?;
        Ok(
            (!keys.contains(Modifiers::SUPER) || mask.contains(Mask::MOD4))
                && (!keys.contains(Modifiers::CONTROL) || mask.contains(Mask::CONTROL))
                && (!keys.contains(Modifiers::ALT) || mask.contains(Mask::MOD1)),
        )
    };
    #[cfg(target_os = "macos")]
    let held = || -> Result<bool, String> {
        use core_graphics::event::CGEventFlags as Flags;
        let flags = crate::paste::modifier_flags()?;
        Ok(
            (!keys.contains(Modifiers::SUPER) || flags.contains(Flags::CGEventFlagCommand))
                && (!keys.contains(Modifiers::CONTROL)
                    || flags.contains(Flags::CGEventFlagControl))
                && (!keys.contains(Modifiers::ALT) || flags.contains(Flags::CGEventFlagAlternate)),
        )
    };
    #[cfg(windows)]
    let held = || -> Result<bool, String> {
        use crate::paste::key_held;
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN};
        Ok(
            (!keys.contains(Modifiers::SUPER) || key_held(VK_LWIN) || key_held(VK_RWIN))
                && (!keys.contains(Modifiers::CONTROL) || key_held(VK_CONTROL))
                && (!keys.contains(Modifiers::ALT) || key_held(VK_MENU)),
        )
    };
    while ACTIVE.load(Ordering::SeqCst) == id && held()? {
        std::thread::sleep(Duration::from_millis(12));
    }
    Ok(())
}
