use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

const LEGACY_NAME: &str = "ClipMan";

pub fn initialize_autostart(app: &AppHandle, _identity_migrated: bool) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    restore_missing_autostart(&app.package_info().name, &current_exe).map_err(|e| e.to_string())?;
    let legacy_enabled = legacy_autostart_enabled()?;
    #[cfg(not(windows))]
    if legacy_enabled || _identity_migrated {
        let autolaunch = app.autolaunch();
        autolaunch.enable().map_err(|e| e.to_string())?;
        if !autolaunch.is_enabled().map_err(|e| e.to_string())? {
            return Err("The ClipLeaf autostart entry was not registered".to_string());
        }
        log::info!(
            "Registered the ClipLeaf autostart entry at {}",
            current_exe.display()
        );
    }
    if legacy_enabled {
        disable_legacy_autostart()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn legacy_autostart() -> Result<auto_launch::AutoLaunch, String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name(LEGACY_NAME)
        .set_app_path(&current_exe.display().to_string())
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build()
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn legacy_autostart_enabled() -> Result<bool, String> {
    legacy_autostart()?.is_enabled().map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn disable_legacy_autostart() -> Result<(), String> {
    legacy_autostart()?.disable().map_err(|e| e.to_string())
}

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
const STARTUP_APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[cfg(windows)]
fn restore_missing_autostart(name: &str, exe: &std::path::Path) -> std::io::Result<()> {
    use winreg::{enums::KEY_SET_VALUE, HKCU};

    match HKCU
        .open_subkey(RUN_KEY)
        .and_then(|key| key.get_raw_value(name))
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let (key, _) = HKCU.create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)?;
            key.set_value(name, &format!(r#""{}" --minimized"#, exe.display()))
        }
        Err(e) => Err(e),
    }
}

#[cfg(windows)]
fn legacy_autostart_enabled() -> Result<bool, String> {
    use std::io::ErrorKind::NotFound;
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let registered = hkcu
        .open_subkey(RUN_KEY)
        .and_then(|key| key.get_value::<String, _>(LEGACY_NAME));
    match registered {
        Ok(_) => {}
        Err(e) if e.kind() == NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    }
    let approved = hkcu
        .open_subkey(STARTUP_APPROVED_KEY)
        .and_then(|key| key.get_raw_value(LEGACY_NAME));
    match approved {
        Ok(value) => Ok(value.bytes.len() < 8 || value.bytes.iter().rev().take(8).all(|b| *b == 0)),
        Err(e) if e.kind() == NotFound => Ok(true),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(windows)]
fn disable_legacy_autostart() -> Result<(), String> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, KEY_SET_VALUE},
        RegKey,
    };

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .and_then(|key| key.delete_value(LEGACY_NAME))
        .map_err(|e| e.to_string())
}

pub fn apply_autostart_setting(app: &AppHandle, enable_autostart: bool) -> Result<(), String> {
    let result = if enable_autostart {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    };

    result.map_err(|e| format!("Failed to update autostart: {}", e))
}
