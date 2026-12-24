pub(crate) mod hold;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::settings::Settings;
use crate::window::{ForegroundWindowStore, QuickBarPanel, QuickBarPanelStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Recent,
    Pinned,
    Previous,
}

fn bindings(settings: &Settings) -> [(ShortcutAction, &'static str, Option<&str>); 3] {
    [
        (
            ShortcutAction::Recent,
            "globalShortcut",
            Some(&settings.global_shortcut),
        ),
        (
            ShortcutAction::Pinned,
            "pinnedShortcut",
            settings.pinned_shortcut.as_deref(),
        ),
        (
            ShortcutAction::Previous,
            "previousShortcut",
            settings.previous_shortcut.as_deref(),
        ),
    ]
}

pub trait ShortcutRegistry {
    fn register(&self, shortcut: &str, action: ShortcutAction) -> Result<(), String>;
    fn unregister(&self, shortcut: &str) -> Result<(), String>;
}

pub struct AppShortcutRegistry<'a> {
    pub app: &'a AppHandle,
    pub foreground_store: ForegroundWindowStore,
    pub panel_store: QuickBarPanelStore,
}

impl ShortcutRegistry for AppShortcutRegistry<'_> {
    fn register(&self, shortcut: &str, action: ShortcutAction) -> Result<(), String> {
        register_shortcut(
            self.app,
            shortcut,
            self.foreground_store.clone(),
            self.panel_store.clone(),
            action,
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

pub fn parse_shortcut(value: &str) -> Result<Shortcut, String> {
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

fn register_shortcut(
    app: &AppHandle,
    shortcut: &str,
    foreground_store: ForegroundWindowStore,
    panel_store: QuickBarPanelStore,
    action: ShortcutAction,
) -> Result<(), String> {
    let app_clone = app.clone();
    let shortcut_display = shortcut.to_string();
    let parsed = parse_shortcut(shortcut)?;

    app.global_shortcut()
        .on_shortcut(parsed, move |_app, _shortcut, event| {
            let panel = match action {
                ShortcutAction::Previous => {
                    if event.state == ShortcutState::Released {
                        crate::paste::paste_previous(&app_clone);
                    }
                    return;
                }
                ShortcutAction::Recent => QuickBarPanel::Recent,
                ShortcutAction::Pinned => QuickBarPanel::Pinned,
            };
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
                    if panel == QuickBarPanel::Recent {
                        return hold::press(
                            &app_for_action,
                            &foreground_store,
                            &panel_store,
                            parsed.mods,
                        );
                    }
                    hold::cancel();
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

const PASTE: &str = "CommandOrControl+V";

fn paste_binding(settings: &Settings) -> Result<Option<ShortcutAction>, String> {
    let paste = parse_shortcut(PASTE)?;
    for (action, _, key) in bindings(settings) {
        if key.map(parse_shortcut).transpose()? == Some(paste) {
            return Ok(Some(action));
        }
    }
    Ok(None)
}

pub fn release_paste_key(
    app: &AppHandle,
    settings: &Settings,
) -> Result<Option<ShortcutAction>, String> {
    let keys = app.global_shortcut();
    if !keys.is_registered(PASTE) {
        return Ok(None);
    }
    let binding = paste_binding(settings)?.ok_or("Paste shortcut is busy")?;
    keys.unregister(PASTE).map_err(|e| e.to_string())?;
    Ok(Some(binding))
}

pub fn restore_paste_key(app: &AppHandle, action: ShortcutAction) -> Result<(), String> {
    use tauri::Manager;
    let state = app.state::<crate::AppState>();
    if paste_binding(&state.settings.get())? == Some(action) {
        register_shortcut(
            app,
            PASTE,
            state.quickbar_foreground_window.clone(),
            state.quickbar_panel.clone(),
            action,
        )?;
    }
    Ok(())
}

pub fn apply_shortcut_changes(
    registry: &impl ShortcutRegistry,
    from: &Settings,
    to: &Settings,
) -> Result<(), String> {
    let changes: Vec<_> = bindings(from)
        .into_iter()
        .zip(bindings(to))
        .map(|((action, _, old), (_, _, new))| (old, new, action))
        .filter(|(old, new, _)| old != new)
        .collect();

    for &(old, _, action) in &changes {
        if let Some(old) = old {
            if let Err(e) = registry.unregister(old) {
                log::warn!("Failed to unregister old {action:?} shortcut '{old}': {e}");
            }
        }
    }

    let result = changes.iter().try_for_each(|&(_, new, action)| match new {
        Some(new) => registry.register(new, action),
        None => Ok(()),
    });

    if result.is_err() {
        for &(_, new, _) in &changes {
            if let Some(new) = new {
                if let Err(error) = registry.unregister(new) {
                    log::warn!("Failed to unregister shortcut during rollback: {error}");
                }
            }
        }
        for &(old, _, action) in &changes {
            if let Some(old) = old {
                if let Err(e) = registry.register(old, action) {
                    log::warn!("Failed to restore old {action:?} shortcut '{old}': {e}");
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
    bindings(&settings)
        .into_iter()
        .filter_map(|(_, field, key)| key.filter(|key| !keys.is_registered(*key)).map(|_| field))
        .collect()
}

#[tauri::command]
pub fn shortcut_failures(app: AppHandle) -> Result<Vec<&'static str>, String> {
    Ok(shortcut_failures_for(&app))
}

pub fn disable_shortcuts(app: &AppHandle, settings: Settings) -> Result<(), String> {
    let keys = app.global_shortcut();
    for (_, _, key) in bindings(&settings) {
        if let Some(key) = key.filter(|key| keys.is_registered(*key)) {
            keys.unregister(key)
                .map_err(|e| format!("Failed to disable shortcut: {e}"))?;
        }
    }
    Ok(())
}

pub fn enable_shortcuts(
    app: &AppHandle,
    settings: Settings,
    foreground_store: ForegroundWindowStore,
    panel_store: QuickBarPanelStore,
) -> Result<(), String> {
    let registry = AppShortcutRegistry {
        app,
        foreground_store,
        panel_store,
    };
    let mut failures = Vec::new();
    for (action, _, key) in bindings(&settings) {
        if let Some(key) = key.filter(|key| !app.global_shortcut().is_registered(*key)) {
            if let Err(error) = registry.register(key, action) {
                failures.push(error);
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn keys(main: &str, pinned: Option<&str>, previous: Option<&str>) -> Settings {
        Settings {
            global_shortcut: main.into(),
            pinned_shortcut: pinned.map(str::to_owned),
            previous_shortcut: previous.map(str::to_owned),
            ..Settings::default()
        }
    }

    #[test]
    fn simulated_paste_recognizes_the_registered_binding_by_parsed_key() {
        assert_eq!(paste_binding(&Settings::default()).unwrap(), None);
        assert_eq!(
            paste_binding(&keys("CommandOrControl+V", None, None)).unwrap(),
            Some(ShortcutAction::Recent)
        );
        let settings = keys("F6", Some("F7"), Some("cmdorctrl+KeyV"));
        assert_eq!(
            paste_binding(&settings).unwrap(),
            Some(ShortcutAction::Previous)
        );
    }

    #[test]
    fn previous_can_swap_with_favorites_and_roll_back() {
        let before = keys("A", Some("B"), Some("C"));
        let after = keys("A", Some("C"), Some("B"));
        let registry = FakeRegistry {
            failing_registrations: vec![("B", ShortcutAction::Previous)],
            ..FakeRegistry::default()
        };
        assert!(apply_shortcut_changes(&registry, &before, &after).is_err());
        assert_eq!(
            registry.calls(),
            vec![
                "unregister B",
                "unregister C",
                "register C Pinned",
                "register B Previous",
                "unregister C",
                "unregister B",
                "register B Pinned",
                "register C Previous"
            ]
        );
        let registry = FakeRegistry::default();
        let unset = keys("A", Some("B"), None);
        apply_shortcut_changes(&registry, &unset, &before).unwrap();
        apply_shortcut_changes(&registry, &before, &unset).unwrap();
        assert_eq!(
            registry.calls(),
            vec!["register C Previous", "unregister C"]
        );
    }

    #[derive(Default)]
    struct FakeRegistry {
        calls: RefCell<Vec<String>>,
        failing_registrations: Vec<(&'static str, ShortcutAction)>,
        failing_unregistrations: Vec<&'static str>,
    }

    impl FakeRegistry {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl ShortcutRegistry for FakeRegistry {
        fn register(&self, shortcut: &str, action: ShortcutAction) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push(format!("register {shortcut} {action:?}"));
            if self.failing_registrations.contains(&(shortcut, action)) {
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
    fn swapping_shortcuts_unregisters_all_old_keys_before_registering_new_ones() {
        let registry = FakeRegistry::default();

        apply_shortcut_changes(
            &registry,
            &keys("A", Some("B"), None),
            &keys("B", Some("A"), None),
        )
        .unwrap();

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
            failing_registrations: vec![("A", ShortcutAction::Pinned)],
            ..FakeRegistry::default()
        };

        let error = apply_shortcut_changes(
            &registry,
            &keys("A", Some("B"), None),
            &keys("B", Some("A"), None),
        )
        .unwrap_err();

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
            failing_registrations: vec![
                ("C", ShortcutAction::Recent),
                ("A", ShortcutAction::Recent),
            ],
            ..FakeRegistry::default()
        };

        let error =
            apply_shortcut_changes(&registry, &keys("A", None, None), &keys("C", None, None))
                .unwrap_err();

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

        apply_shortcut_changes(
            &registry,
            &keys("A", Some("B"), None),
            &keys("A", Some("B"), None),
        )
        .unwrap();

        assert!(registry.calls().is_empty());
    }

    #[test]
    fn removing_the_pinned_shortcut_only_unregisters_it() {
        let registry = FakeRegistry::default();

        apply_shortcut_changes(
            &registry,
            &keys("A", Some("B"), None),
            &keys("A", None, None),
        )
        .unwrap();

        assert_eq!(vec!["unregister B"], registry.calls());
    }

    #[test]
    fn failed_unregister_of_an_old_key_does_not_block_registration() {
        let registry = FakeRegistry {
            failing_unregistrations: vec!["A"],
            ..FakeRegistry::default()
        };

        apply_shortcut_changes(
            &registry,
            &keys("A", None, None),
            &keys("C", Some("D"), None),
        )
        .unwrap();

        assert_eq!(
            vec!["unregister A", "register C Recent", "register D Pinned"],
            registry.calls()
        );
    }
}
