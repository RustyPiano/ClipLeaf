pub fn hardware_id() -> Result<String, String> {
    let raw = read_id()?;
    let id = raw.trim();
    if id.is_empty() || id == "uninitialized" {
        return Err("Missing hardware identifier".into());
    }
    Ok(id.to_owned())
}

#[cfg(target_os = "macos")]
fn read_id() -> Result<String, String> {
    let output = std::process::Command::new("/usr/sbin/ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("ioreg failed: {}", output.status));
    }
    String::from_utf8(output.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("\"IOPlatformUUID\" = \"")?
                .strip_suffix('"')
                .map(str::to_owned)
        })
        .ok_or_else(|| "Missing IOPlatformUUID".to_owned())
}

#[cfg(windows)]
fn read_id() -> Result<String, String> {
    use winreg::{
        enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
        RegKey,
    };
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Cryptography",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .and_then(|key| key.get_value("MachineGuid"))
        .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn read_id() -> Result<String, String> {
    std::fs::read_to_string("/etc/machine-id").map_err(|e| e.to_string())
}

pub fn name() -> Result<String, String> {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    let name = {
        let output = std::process::Command::new("/usr/sbin/scutil")
            .args(["--get", "ComputerName"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!("Computer name unavailable: {}", output.status));
        }
        String::from_utf8(output.stdout).map_err(|e| e.to_string())?
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").map_err(|e| e.to_string())?;
    if name.trim().is_empty() {
        return Err("Missing computer name".into());
    }
    Ok(name.trim().to_owned())
}

#[cfg(target_os = "macos")]
pub fn locked() -> Result<bool, String> {
    use objc2_core_foundation::{kCFBooleanFalse, CFDictionary, CFRetained, CFString};
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> *mut CFDictionary;
    }
    let key = CFString::from_str("CGSSessionScreenIsLocked");
    unsafe {
        let raw = std::ptr::NonNull::new(CGSessionCopyCurrentDictionary())
            .ok_or("Missing login session")?;
        let session = CFRetained::from_raw(raw);
        let value = session.value(std::ptr::from_ref(&*key).cast());
        Ok(!value.is_null()
            && !kCFBooleanFalse.is_some_and(|v| std::ptr::from_ref(v).cast() == value))
    }
}

#[cfg(windows)]
pub fn locked() -> Result<bool, String> {
    use windows::{core::PWSTR, Win32::System::RemoteDesktop::*};
    let mut buffer = PWSTR::null();
    let mut len = 0;
    unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut len,
        )
        .map_err(|e| e.to_string())?;
        if buffer.is_null() {
            return Err("Missing session state".into());
        }
        let locked = if len as usize >= std::mem::size_of::<WTSINFOEXW>() {
            let info = &*buffer.0.cast::<WTSINFOEXW>();
            info.Level != 1
                || info.Data.WTSInfoExLevel1.SessionFlags != WTS_SESSIONSTATE_UNLOCK as i32
        } else {
            true
        };
        WTSFreeMemory(buffer.0.cast());
        Ok(locked)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn locked() -> Result<bool, String> {
    Ok(false)
}
