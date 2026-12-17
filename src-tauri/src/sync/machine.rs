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
