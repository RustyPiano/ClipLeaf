use tauri::{AppHandle, Emitter};

use crate::settings::Settings;
use crate::shortcuts::{apply_shortcut_changes, AppShortcutRegistry};
use crate::tray::{update_tray_menu, TRAY_ID};
use crate::AppState;

#[derive(serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingsUpdateResult {
    settings: Settings,
    warning: Option<String>,
}

pub trait SettingsEffects {
    fn apply_autostart(&self, enable: bool) -> Result<(), String>;
    fn apply_shortcuts(&self, from: &Settings, to: &Settings) -> Result<(), String>;
    fn save(&self, settings: &Settings) -> Result<(), String>;
}

struct AppSettingsEffects<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
}

impl SettingsEffects for AppSettingsEffects<'_> {
    fn apply_autostart(&self, enable: bool) -> Result<(), String> {
        crate::autostart::apply_autostart_setting(self.app, enable)
    }

    fn apply_shortcuts(&self, from: &Settings, to: &Settings) -> Result<(), String> {
        let registry = AppShortcutRegistry {
            app: self.app,
            foreground_store: self.state.quickbar_foreground_window.clone(),
            panel_store: self.state.quickbar_panel.clone(),
        };
        apply_shortcut_changes(&registry, from, to)
    }

    fn save(&self, settings: &Settings) -> Result<(), String> {
        self.state.settings.save(self.app, settings)
    }
}

pub fn apply_settings_update(
    old: &Settings,
    mut settings: Settings,
    effects: &impl SettingsEffects,
) -> Result<Settings, String> {
    settings.custom_data_path = old.custom_data_path.clone();
    settings.capture_paused = old.capture_paused;
    settings.onboarding_completed = old.onboarding_completed;

    let autostart_changed = old.enable_autostart != settings.enable_autostart;
    let rollback_autostart = |reason: &str| {
        if autostart_changed {
            if let Err(rollback_error) = effects.apply_autostart(old.enable_autostart) {
                log::warn!("Failed to roll back autostart after {reason}: {rollback_error}");
            }
        }
    };

    if autostart_changed {
        effects.apply_autostart(settings.enable_autostart)?;
        log::info!(
            "Autostart {} successfully",
            if settings.enable_autostart {
                "enabled"
            } else {
                "disabled"
            }
        );
    }

    if let Err(e) = effects.apply_shortcuts(old, &settings) {
        rollback_autostart("shortcut update failed");
        return Err(e);
    }

    if let Err(e) = effects.save(&settings) {
        if let Err(rollback_error) = effects.apply_shortcuts(&settings, old) {
            log::warn!(
                "Failed to roll back shortcuts after settings save failed: {}",
                rollback_error
            );
        }
        rollback_autostart("settings save failed");
        return Err(e);
    }

    Ok(settings)
}

fn requested_settings(old: &Settings, settings: Option<Settings>) -> Result<Settings, String> {
    settings
        .unwrap_or_else(|| Settings {
            max_history_items: old.max_history_items,
            ..Settings::default()
        })
        .validate_and_normalize()
}

fn merge_changes(
    current: &Settings,
    previous: Settings,
    mut next: Settings,
) -> Result<Settings, String> {
    if next.ignored_apps != previous.ignored_apps {
        next.ignored_apps.extend(
            current
                .ignored_apps
                .iter()
                .filter(|name| !previous.ignored_apps.contains(name))
                .cloned(),
        );
    }
    let saved = serde_json::to_value(current).map_err(|error| error.to_string())?;
    let before = serde_json::to_value(previous).map_err(|error| error.to_string())?;
    let mut updated = serde_json::to_value(next).map_err(|error| error.to_string())?;
    for (key, value) in updated.as_object_mut().unwrap() {
        if *value == before[key] {
            *value = saved[key].clone();
        }
    }
    serde_json::from_value(updated).map_err(|error| error.to_string())
}

pub fn update_settings_blocking(
    app: &AppHandle,
    state: &AppState,
    settings: Option<Settings>,
    previous: Option<Settings>,
) -> Result<SettingsUpdateResult, String> {
    let _settings_write_guard = state.settings_write_lock.lock().unwrap();
    let old = state.settings.get();
    let settings = match settings {
        Some(next) => Some(merge_changes(
            &old,
            previous.ok_or("Missing previous settings")?,
            next,
        )?),
        None => None,
    };
    let settings = requested_settings(&old, settings)?;
    let settings = apply_settings_update(&old, settings, &AppSettingsEffects { app, state })?;

    state.settings.set(settings.clone());
    let _ = app.emit("settings-changed", ());

    if old.tray_labels_only != settings.tray_labels_only
        || old.hide_tray_recent != settings.hide_tray_recent
        || old.tray_text_length != settings.tray_text_length
        || old.max_pinned_in_tray != settings.max_pinned_in_tray
        || old.max_recent_in_tray != settings.max_recent_in_tray
        || old.locale != settings.locale
    {
        let restricted = (settings.tray_labels_only && !old.tray_labels_only)
            || (settings.hide_tray_recent && !old.hide_tray_recent)
            || settings.max_recent_in_tray < old.max_recent_in_tray
            || settings.max_pinned_in_tray < old.max_pinned_in_tray
            || settings.tray_text_length < old.tray_text_length;
        if let Err(error) = crate::tray::refresh_menu(app, restricted, None) {
            log::error!("Could not apply tray settings: {error}");
            let message = if settings.locale == "zh-CN" {
                "设置已保存，但托盘菜单更新失败。请重启 ClipLeaf。"
            } else {
                "Settings were saved, but the tray menu could not be updated. Restart ClipLeaf."
            };
            crate::notify_issue(app, "ClipLeaf", message);
        }
    }

    if old.tray_click_opens_quickbar != settings.tray_click_opens_quickbar {
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            if let Err(e) = tray.set_show_menu_on_left_click(!settings.tray_click_opens_quickbar) {
                log::error!("Failed to update tray click behavior: {e}");
            }
        }
    }

    if old.win_v_opens_quickbar != settings.win_v_opens_quickbar {
        crate::window::set_win_v_opens_quickbar(settings.win_v_opens_quickbar);
    }

    let warning = if old.max_history_items != settings.max_history_items
        || old.history_retention_days != settings.history_retention_days
    {
        match prune_history(app, state) {
            Ok(()) => None,
            Err(error) => {
                let warning = format!("Settings saved, but history cleanup failed: {error}");
                log::warn!("{warning}");
                Some(warning)
            }
        }
    } else {
        None
    };
    Ok(SettingsUpdateResult { settings, warning })
}

fn prune_history(app: &AppHandle, state: &AppState) -> rusqlite::Result<()> {
    let removed = {
        let storage = state.storage.lock().unwrap();
        let settings = state.settings.get();
        storage.trim_history(settings.max_history_items, settings.history_retention_days)?
    };
    if !removed.is_empty() {
        update_tray_menu(app);
        crate::clipboard::emit_history_trimmed(app, removed);
    }
    Ok(())
}

pub fn start_history_expiry(app: AppHandle) {
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        loop {
            if app
                .state::<AppState>()
                .settings
                .get()
                .history_retention_days
                != 0
            {
                let app = app.clone();
                let result = tauri::async_runtime::spawn_blocking(move || {
                    prune_history(&app, &app.state::<AppState>())
                })
                .await;
                if !matches!(result, Ok(Ok(()))) {
                    log::error!("History expiration failed: {result:?}");
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
}

pub fn set_capture_paused(
    app: &AppHandle,
    state: &AppState,
    paused: Option<bool>,
) -> Result<(), String> {
    let _guard = state.settings_write_lock.lock().unwrap();
    let mut settings = state.settings.get();
    settings.capture_paused = paused.unwrap_or(!settings.capture_paused);
    state.settings.save(app, &settings)?;
    state.settings.set(settings);
    let _ = app.emit("settings-changed", ());
    crate::tray::update_indicator(app);
    update_tray_menu(app);
    Ok(())
}

pub fn complete_onboarding(
    app: &AppHandle,
    state: &AppState,
    auto_paste: bool,
) -> Result<(), String> {
    let _settings_write_guard = state.settings_write_lock.lock().unwrap();
    let mut settings = state.settings.get();
    if settings.onboarding_completed && settings.auto_paste == auto_paste {
        return Ok(());
    }
    settings.auto_paste = auto_paste;
    settings.onboarding_completed = true;
    state.settings.save(app, &settings)?;
    state.settings.set(settings);
    let _ = app.emit("settings-changed", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeEffects {
        calls: RefCell<Vec<String>>,
        saved: RefCell<Option<Settings>>,
        failing_autostart: Option<bool>,
        failing_shortcut_target: Option<&'static str>,
        fail_save: bool,
    }

    impl FakeEffects {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl SettingsEffects for FakeEffects {
        fn apply_autostart(&self, enable: bool) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("autostart {enable}"));
            if self.failing_autostart == Some(enable) {
                return Err("autostart failed".to_string());
            }
            Ok(())
        }

        fn apply_shortcuts(&self, from: &Settings, to: &Settings) -> Result<(), String> {
            self.calls.borrow_mut().push(format!(
                "shortcuts {} -> {}",
                from.global_shortcut, to.global_shortcut
            ));
            if self.failing_shortcut_target == Some(to.global_shortcut.as_str()) {
                return Err(format!("{} is taken", to.global_shortcut));
            }
            Ok(())
        }

        fn save(&self, settings: &Settings) -> Result<(), String> {
            self.calls.borrow_mut().push("save".to_string());
            if self.fail_save {
                return Err("disk full".to_string());
            }
            *self.saved.borrow_mut() = Some(settings.clone());
            Ok(())
        }
    }

    fn settings(global_shortcut: &str, enable_autostart: bool) -> Settings {
        Settings {
            global_shortcut: global_shortcut.to_string(),
            enable_autostart,
            ..Settings::default()
        }
    }

    #[test]
    fn embedded_and_standalone_settings_preserve_independent_changes() {
        let previous = Settings::default();
        let current = Settings {
            history_retention_days: 365,
            auto_paste: false,
            ignored_apps: vec!["Mail".into()],
            ..previous.clone()
        };
        let next = Settings {
            enable_autostart: true,
            ignored_apps: vec!["Notes".into()],
            ..previous.clone()
        };
        let merged = merge_changes(&current, previous, next)
            .unwrap()
            .validate_and_normalize()
            .unwrap();
        assert_eq!(merged.history_retention_days, 365);
        assert!(!merged.auto_paste);
        assert!(merged.enable_autostart);
        assert!(merged.ignored_apps.contains(&"Notes".to_string()));
        assert!(merged.ignored_apps.contains(&"Mail".to_string()));
    }

    #[test]
    fn reset_preserves_history_limit_and_disables_expiration() {
        let old = Settings {
            max_history_items: 321,
            history_retention_days: 7,
            ..Settings::default()
        };
        let reset = requested_settings(&old, None).unwrap();
        assert_eq!(reset.max_history_items, 321);
        assert_eq!(reset.history_retention_days, 0);
    }

    #[test]
    fn update_keeps_data_path_capture_pause_and_onboarding_state() {
        let old = Settings {
            custom_data_path: Some("/data/clipleaf".to_string()),
            capture_paused: true,
            onboarding_completed: false,
            ..settings("A", false)
        };
        let requested = Settings {
            custom_data_path: None,
            capture_paused: false,
            onboarding_completed: true,
            max_history_items: 250,
            ..settings("A", false)
        };
        let effects = FakeEffects::default();

        let updated = apply_settings_update(&old, requested, &effects).unwrap();

        for result in [updated, effects.saved.borrow().clone().unwrap()] {
            assert_eq!(Some("/data/clipleaf".to_string()), result.custom_data_path);
            assert!(result.capture_paused);
            assert!(!result.onboarding_completed);
            assert_eq!(250, result.max_history_items);
        }
        assert_eq!(vec!["shortcuts A -> A", "save"], effects.calls());
    }

    #[test]
    fn failed_save_rolls_back_shortcuts_before_autostart() {
        let effects = FakeEffects {
            fail_save: true,
            ..FakeEffects::default()
        };

        let error = apply_settings_update(&settings("A", false), settings("B", true), &effects)
            .unwrap_err();

        assert_eq!("disk full", error);
        assert_eq!(
            vec![
                "autostart true",
                "shortcuts A -> B",
                "save",
                "shortcuts B -> A",
                "autostart false",
            ],
            effects.calls()
        );
    }

    #[test]
    fn failed_shortcut_update_rolls_back_autostart_without_saving() {
        let effects = FakeEffects {
            failing_shortcut_target: Some("B"),
            ..FakeEffects::default()
        };

        let error = apply_settings_update(&settings("A", false), settings("B", true), &effects)
            .unwrap_err();

        assert_eq!("B is taken", error);
        assert_eq!(
            vec!["autostart true", "shortcuts A -> B", "autostart false"],
            effects.calls()
        );
    }

    #[test]
    fn failed_autostart_change_stops_before_shortcuts() {
        let effects = FakeEffects {
            failing_autostart: Some(true),
            ..FakeEffects::default()
        };

        let error = apply_settings_update(&settings("A", false), settings("B", true), &effects)
            .unwrap_err();

        assert_eq!("autostart failed", error);
        assert_eq!(vec!["autostart true"], effects.calls());
    }

    #[test]
    fn unchanged_autostart_is_not_touched_during_rollback() {
        let effects = FakeEffects {
            fail_save: true,
            ..FakeEffects::default()
        };

        apply_settings_update(&settings("A", true), settings("B", true), &effects).unwrap_err();

        assert_eq!(
            vec!["shortcuts A -> B", "save", "shortcuts B -> A"],
            effects.calls()
        );
    }

    #[test]
    fn failed_rollback_still_returns_the_save_error() {
        let effects = FakeEffects {
            fail_save: true,
            failing_shortcut_target: Some("A"),
            failing_autostart: Some(false),
            ..FakeEffects::default()
        };

        let error = apply_settings_update(&settings("A", false), settings("B", true), &effects)
            .unwrap_err();

        assert_eq!("disk full", error);
        assert_eq!(
            vec![
                "autostart true",
                "shortcuts A -> B",
                "save",
                "shortcuts B -> A",
                "autostart false",
            ],
            effects.calls()
        );
    }
}
