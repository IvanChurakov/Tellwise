//! "Start with Windows": a value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! pointing at this exe (off by default). Its name is the app's honest name.

use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Tellwise";
/// The entry's name before the app was renamed to Tellwise.
const LEGACY_VALUE_NAME: &str = "Interview Helper";

/// Tells a sign-in start from a manual one: only the overlay appears then.
const AUTOSTART_ARG: &str = "--autostart";

pub fn started_by_windows() -> bool {
    std::env::args().any(|a| a == AUTOSTART_ARG)
}

/// The command line Windows runs at sign-in.
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

#[cfg(windows)]
mod imp {
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
        core::HSTRING,
    };

    use super::{RUN_KEY, VALUE_NAME};

    pub fn read() -> Option<String> {
        read_named(VALUE_NAME)
    }

    pub fn read_named(value_name: &str) -> Option<String> {
        let (key, name) = (HSTRING::from(RUN_KEY), HSTRING::from(value_name));
        let mut buf = vec![0u16; 1024];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: the buffer and its size in bytes are valid for the call.
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes))
        };
        if status.is_err() {
            return None;
        }
        let len = (bytes as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
    }

    pub fn write(command: &str) -> Result<(), String> {
        let (key, name) = (HSTRING::from(RUN_KEY), HSTRING::from(VALUE_NAME));
        let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 string of the given byte length.
        let status = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32)
        };
        status.ok().map_err(|e| e.to_string())
    }

    pub fn delete() -> Result<(), String> {
        delete_named(VALUE_NAME)
    }

    pub fn delete_named(value_name: &str) -> Result<(), String> {
        let (key, name) = (HSTRING::from(RUN_KEY), HSTRING::from(value_name));
        // SAFETY: plain strings; a missing value is not an error for us.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
        if status.is_ok() || read_named(value_name).is_none() { Ok(()) } else { status.ok().map_err(|e| e.to_string()) }
    }
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    imp::read().is_some()
}

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        imp::write(&run_command(&exe))
    } else {
        imp::delete()
    }
}

/// An entry under the app's old name becomes one under the new name, pointing at this exe (the
/// old one points at an exe that the new install no longer has).
#[cfg(windows)]
pub fn migrate_legacy() {
    if imp::read_named(LEGACY_VALUE_NAME).is_none() {
        return;
    }
    let moved = set(true).and_then(|()| imp::delete_named(LEGACY_VALUE_NAME));
    if let Err(e) = moved {
        log::warn!("autostart: {e}");
    }
}

/// Keeps the entry pointing at this exe if the app was moved or updated elsewhere.
#[cfg(windows)]
pub fn refresh() {
    let Some(current) = imp::read() else { return };
    if let Ok(exe) = std::env::current_exe() {
        let wanted = run_command(&exe);
        if current != wanted && let Err(e) = imp::write(&wanted) {
            log::warn!("autostart: {e}");
        }
    }
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set(_enabled: bool) -> Result<(), String> {
    Err("not supported".into())
}

#[cfg(not(windows))]
pub fn refresh() {}

#[cfg(not(windows))]
pub fn migrate_legacy() {}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    set(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_with_spaces() {
        let cmd = run_command(Path::new(r"C:\Program Files\Tellwise\tellwise.exe"));
        assert_eq!(cmd, r#""C:\Program Files\Tellwise\tellwise.exe" --autostart"#);
    }
}
