use std::sync::{Arc, Mutex};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tokio::sync::mpsc;

use crate::settings::Settings;
use crate::window::{ForegroundWindowStore, QuickBarPanel, QuickBarPanelStore};

pub trait ShortcutRegistry {
    fn register(&self, shortcut: &str, panel: QuickBarPanel) -> Result<(), String>;
    fn unregister(&self, shortcut: &str) -> Result<(), String>;
}

pub struct AppShortcutRegistry<'a> {
    pub app: &'a AppHandle,
    pub foreground_store: ForegroundWindowStore,
    pub panel_store: QuickBarPanelStore,
}

impl ShortcutRegistry for AppShortcutRegistry<'_> {
    fn register(&self, shortcut: &str, panel: QuickBarPanel) -> Result<(), String> {
        register_quickbar_shortcut(
            self.app,
            shortcut,
            self.foreground_store.clone(),
            self.panel_store.clone(),
            panel,
        )
    }

    fn unregister(&self, shortcut: &str) -> Result<(), String> {
        if !self.app.global_shortcut().is_registered(shortcut) {
            return Ok(());
        }
        self.app
            .global_shortcut()
            .unregister(shortcut)
            .map_err(|e| e.to_string())
    }
}

pub fn parse_quickbar_shortcut(value: &str) -> Result<Shortcut, String> {
    use Code::*;
    let shortcut = value
        .parse::<Shortcut>()
        .map_err(|error| format!("Invalid shortcut: {error}"))?;
    const FUNCTION_KEYS: [Code; 24] = [
        F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19, F20,
        F21, F22, F23, F24,
    ];
    if FUNCTION_KEYS.contains(&shortcut.key)
        || shortcut
            .mods
            .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        Ok(shortcut)
    } else {
        Err("Shortcut requires a modifier or function key".into())
    }
}

pub fn register_quickbar_shortcut(
    app: &AppHandle,
    shortcut: &str,
    foreground_store: ForegroundWindowStore,
    panel_store: QuickBarPanelStore,
    panel: QuickBarPanel,
) -> Result<(), String> {
    let app_clone = app.clone();
    let shortcut_display = shortcut.to_string();
    let parsed = parse_quickbar_shortcut(shortcut)?;

    app.global_shortcut()
        .on_shortcut(parsed, move |_app, _shortcut, event| {
            if !matches!(event.state, ShortcutState::Pressed) {
                return;
            }
            log::info!("Global shortcut triggered: {}", shortcut_display);

            let app_for_action = app_clone.clone();
            let foreground_store = foreground_store.clone();
            let panel_store = panel_store.clone();
            if let Err(e) = crate::window::run_action_on_main_thread(
                &app_clone,
                "show_quickbar_from_shortcut",
                move || {
                    crate::window::toggle_quickbar_with_panel(
                        &app_for_action,
                        &foreground_store,
                        &panel_store,
                        panel,
                    )
                },
            ) {
                log::error!("Failed to show QuickBar: {}", e);
            }
        })
        .map_err(|e| format!("Failed to register shortcut '{}': {}", shortcut, e))
}

pub fn apply_shortcut_changes(
    registry: &impl ShortcutRegistry,
    old_shortcut: &str,
    old_pinned_shortcut: Option<&str>,
    new_shortcut: &str,
    new_pinned_shortcut: Option<&str>,
) -> Result<(), String> {
    let changes: Vec<_> = [
        (
            Some(old_shortcut),
            Some(new_shortcut),
            QuickBarPanel::Recent,
        ),
        (
            old_pinned_shortcut,
            new_pinned_shortcut,
            QuickBarPanel::Pinned,
        ),
    ]
    .into_iter()
    .filter(|(old, new, _)| old != new)
    .collect();

    for &(old, _, panel) in &changes {
        if let Some(old) = old {
            if let Err(e) = registry.unregister(old) {
                log::warn!("Failed to unregister old {panel:?} shortcut '{old}': {e}");
            }
        }
    }

    let result = changes.iter().try_for_each(|&(_, new, panel)| match new {
        Some(new) => registry.register(new, panel),
        None => Ok(()),
    });

    if result.is_err() {
        for &(_, new, _) in &changes {
            if let Some(new) = new {
                let _ = registry.unregister(new);
            }
        }
        for &(old, _, panel) in &changes {
            if let Some(old) = old {
                if let Err(e) = registry.register(old, panel) {
                    log::warn!("Failed to restore old {panel:?} shortcut '{old}': {e}");
                }
            }
        }
    }

    result
}

pub fn shortcut_failures_for(app: &AppHandle) -> Vec<&'static str> {
    use tauri::Manager;
    let settings = app.state::<crate::AppState>().settings.get();
    let keys = app.global_shortcut();
    let mut failed = Vec::new();
    if !keys.is_registered(settings.global_shortcut.as_str()) {
        failed.push("globalShortcut");
    }
    if settings
        .pinned_shortcut
        .as_deref()
        .is_some_and(|key| !keys.is_registered(key))
    {
        failed.push("pinnedShortcut");
    }
    failed
}

#[tauri::command]
pub fn shortcut_failures(app: AppHandle) -> Result<Vec<&'static str>, String> {
    Ok(shortcut_failures_for(&app))
}

pub fn disable_quickbar_shortcuts(app: &AppHandle, settings: Settings) -> Result<(), String> {
    let current_shortcut = settings.global_shortcut;

    if app
        .global_shortcut()
        .is_registered(current_shortcut.as_str())
    {
        app.global_shortcut()
            .unregister(current_shortcut.as_str())
            .map_err(|e| format!("Failed to disable shortcut: {}", e))?;

        log::info!(
            "Global shortcut '{}' temporarily disabled",
            current_shortcut
        );
    }

    if let Some(pinned_shortcut) = settings.pinned_shortcut {
        if !app
            .global_shortcut()
            .is_registered(pinned_shortcut.as_str())
        {
            return Ok(());
        }
        if let Err(e) = app.global_shortcut().unregister(pinned_shortcut.as_str()) {
            log::warn!(
                "Failed to disable pinned shortcut '{}': {}",
                pinned_shortcut,
                e
            );
        } else {
            log::info!("Pinned shortcut '{}' temporarily disabled", pinned_shortcut);
        }
    }

    Ok(())
}

pub fn enable_quickbar_shortcuts(
    app: &AppHandle,
    settings: Settings,
    foreground_store: ForegroundWindowStore,
    panel_store: QuickBarPanelStore,
) -> Result<(), String> {
    let current_shortcut = settings.global_shortcut;

    let mut failures = Vec::new();
    if !app
        .global_shortcut()
        .is_registered(current_shortcut.as_str())
    {
        if let Err(e) = register_quickbar_shortcut(
            app,
            current_shortcut.as_str(),
            foreground_store.clone(),
            panel_store.clone(),
            QuickBarPanel::Recent,
        ) {
            failures.push(e);
        }
    }

    if let Some(pinned_shortcut) = settings.pinned_shortcut {
        if !app
            .global_shortcut()
            .is_registered(pinned_shortcut.as_str())
        {
            if let Err(e) = register_quickbar_shortcut(
                app,
                pinned_shortcut.as_str(),
                foreground_store,
                panel_store,
                QuickBarPanel::Pinned,
            ) {
                failures.push(e);
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures.join(", "));
    }
    Ok(())
}

struct PasteSteps(Mutex<Option<mpsc::Sender<Option<isize>>>>);

impl PasteSteps {
    fn new(count: usize) -> (Arc<Self>, mpsc::Receiver<Option<isize>>) {
        let (sender, receiver) = mpsc::channel(count);
        (Arc::new(Self(Mutex::new(Some(sender)))), receiver)
    }

    fn push(&self, target: Option<isize>) {
        if let Some(sender) = self.0.lock().unwrap().as_ref() {
            let _ = sender.try_send(target);
        }
    }

    fn cancel(&self) {
        self.0.lock().unwrap().take();
    }
}

#[tauri::command]
pub async fn start_paste_sequence(
    app: AppHandle,
    state: tauri::State<'_, crate::AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    use crate::paste::{ClipAction, UseOutcome, UseRequest};
    use tauri::{Listener, Manager};
    use tauri_plugin_notification::NotificationExt;

    if !(2..=10_000).contains(&ids.len()) {
        return Err("Select between 2 and 10000 clips".into());
    }
    if !crate::accessibility::is_trusted()
        || (cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some())
    {
        return Err("Paste simulation unavailable".into());
    }

    let keys = app.global_shortcut();
    let unavailable = "Paste sequence shortcut unavailable";
    if keys.is_registered("F8") || keys.is_registered("Escape") {
        return Err(unavailable.into());
    }
    let (steps, mut events) = PasteSteps::new(ids.len());
    let next = steps.clone();
    keys.on_shortcut("F8", move |app, _, event| {
        if event.state == ShortcutState::Released {
            match crate::window::active_paste_target(app) {
                Ok(target) => next.push(target),
                Err(_) => next.cancel(),
            }
        }
    })
    .map_err(|_| unavailable.to_string())?;
    let cancel = steps.clone();
    if keys
        .on_shortcut("Escape", move |_, _, event| {
            if event.state == ShortcutState::Pressed {
                cancel.cancel();
            }
        })
        .is_err()
    {
        keys.unregister("F8").map_err(|e| e.to_string())?;
        return Err(unavailable.into());
    }
    let opened = app.listen("quickbar-opened", move |_| {
        steps.cancel();
    });
    let hidden = crate::commands::hide_quickbar(app.clone(), state).await;
    let run = hidden.is_ok();
    tauri::async_runtime::spawn(async move {
        if run {
            let total = ids.len();
            crate::tray::show_progress(&app, Some((0, total)));
            for (index, id) in ids.into_iter().enumerate() {
                let Ok(Some(target)) =
                    tokio::time::timeout(std::time::Duration::from_secs(120), events.recv()).await
                else {
                    break;
                };
                if events.is_closed() {
                    break;
                }
                let state = app.state::<crate::AppState>();
                let request = UseRequest {
                    ids: vec![id],
                    mode: "default".into(),
                    plain: state.settings.get().takes_plain_text(),
                    action: ClipAction::Next(target),
                    hide: false,
                };
                match crate::paste::use_clips(&app, &state, request).await {
                    Ok(UseOutcome::PasteRequested) => {
                        crate::tray::show_progress(&app, Some((index + 1, total)))
                    }
                    Ok(_) => break,
                    Err(_) => {
                        let _ = app
                            .notification()
                            .builder()
                            .title("ClipLeaf")
                            .body(if state.settings.get().locale == "zh-CN" {
                                "连续粘贴已停止，未能粘贴下一条。"
                            } else {
                                "Could not paste the next item. Sequence stopped."
                            })
                            .show();
                        break;
                    }
                }
            }
        }
        crate::tray::show_progress(&app, None);
        app.unlisten(opened);
        for key in ["F8", "Escape"] {
            if let Err(error) = app.global_shortcut().unregister(key) {
                log::error!("Failed to release paste shortcut {key}: {error}");
            }
        }
    });
    hidden
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeRegistry {
        calls: RefCell<Vec<String>>,
        failing_registrations: Vec<(&'static str, QuickBarPanel)>,
        failing_unregistrations: Vec<&'static str>,
    }

    impl FakeRegistry {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl ShortcutRegistry for FakeRegistry {
        fn register(&self, shortcut: &str, panel: QuickBarPanel) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push(format!("register {shortcut} {panel:?}"));
            if self.failing_registrations.contains(&(shortcut, panel)) {
                return Err(format!("{shortcut} is taken"));
            }
            Ok(())
        }

        fn unregister(&self, shortcut: &str) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push(format!("unregister {shortcut}"));
            if self.failing_unregistrations.contains(&shortcut) {
                return Err(format!("{shortcut} was not registered"));
            }
            Ok(())
        }
    }

    #[test]
    fn paste_steps_queue_each_release_and_discard_pending_work_on_cancel() {
        let (steps, mut events) = PasteSteps::new(4);
        steps.push(Some(1));
        assert_eq!(events.try_recv().unwrap(), Some(1));
        steps.push(Some(2));
        steps.push(Some(2));
        steps.push(Some(3));
        assert_eq!(events.try_recv().unwrap(), Some(2));
        assert_eq!(events.try_recv().unwrap(), Some(2));
        steps.cancel();
        assert!(events.is_closed());
    }

    #[test]
    fn swapping_shortcuts_unregisters_all_old_keys_before_registering_new_ones() {
        let registry = FakeRegistry::default();

        apply_shortcut_changes(&registry, "A", Some("B"), "B", Some("A")).unwrap();

        assert_eq!(
            vec![
                "unregister A",
                "unregister B",
                "register B Recent",
                "register A Pinned",
            ],
            registry.calls()
        );
    }

    #[test]
    fn failed_swap_unregisters_new_keys_then_restores_old_ones() {
        let registry = FakeRegistry {
            failing_registrations: vec![("A", QuickBarPanel::Pinned)],
            ..FakeRegistry::default()
        };

        let error = apply_shortcut_changes(&registry, "A", Some("B"), "B", Some("A")).unwrap_err();

        assert_eq!("A is taken", error);
        assert_eq!(
            vec![
                "unregister A",
                "unregister B",
                "register B Recent",
                "register A Pinned",
                "unregister B",
                "unregister A",
                "register A Recent",
                "register B Pinned",
            ],
            registry.calls()
        );
    }

    #[test]
    fn failed_restore_still_returns_the_original_error() {
        let registry = FakeRegistry {
            failing_registrations: vec![("C", QuickBarPanel::Recent), ("A", QuickBarPanel::Recent)],
            ..FakeRegistry::default()
        };

        let error = apply_shortcut_changes(&registry, "A", None, "C", None).unwrap_err();

        assert_eq!("C is taken", error);
        assert_eq!(
            vec![
                "unregister A",
                "register C Recent",
                "unregister C",
                "register A Recent",
            ],
            registry.calls()
        );
    }

    #[test]
    fn unchanged_shortcuts_are_left_registered() {
        let registry = FakeRegistry::default();

        apply_shortcut_changes(&registry, "A", Some("B"), "A", Some("B")).unwrap();

        assert!(registry.calls().is_empty());
    }

    #[test]
    fn removing_the_pinned_shortcut_only_unregisters_it() {
        let registry = FakeRegistry::default();

        apply_shortcut_changes(&registry, "A", Some("B"), "A", None).unwrap();

        assert_eq!(vec!["unregister B"], registry.calls());
    }

    #[test]
    fn failed_unregister_of_an_old_key_does_not_block_registration() {
        let registry = FakeRegistry {
            failing_unregistrations: vec!["A"],
            ..FakeRegistry::default()
        };

        apply_shortcut_changes(&registry, "A", None, "C", Some("D")).unwrap();

        assert_eq!(
            vec!["unregister A", "register C Recent", "register D Pinned"],
            registry.calls()
        );
    }
}
