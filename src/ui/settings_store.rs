//! Saves the window's settings in one small registry key of the current user
//! (`HKEY_CURRENT_USER\Software\Hardware Info`): five DWORD values, written
//! only when the user changes a setting and removed by "Reset to defaults".
//!
//! This is the only code in the program that writes anything, and
//! `tests/privacy.rs` keeps registry writes confined to this file. Failures are
//! reported as `false` and never block the window: the settings then simply
//! last for the session.
#![allow(unsafe_code)]

use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD,
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegGetValueW, RegSetValueExW,
};

use crate::settings::Settings;
use hardware_info::win::wide;

const KEY: &str = "Software\\Hardware Info";
const REFRESH_VALUE: &str = "RefreshSeconds";
const UNIT_VALUE: &str = "TemperatureUnit";
const THEME_VALUE: &str = "Theme";
const RUN_AS_VALUE: &str = "RunAsAdministrator";
const MINIMIZE_VALUE: &str = "MinimizeToTray";

const ERROR_FILE_NOT_FOUND: u32 = 2;

/// The saved settings, or the defaults for anything not saved or not valid.
pub fn load() -> Settings {
    load_from(KEY)
}

/// Saves `settings`. Returns whether every value was written.
pub fn save(settings: &Settings) -> bool {
    save_to(KEY, settings)
}

/// Removes everything this program saved. Returns whether nothing is left.
pub fn clear() -> bool {
    clear_at(KEY)
}

fn load_from(key: &str) -> Settings {
    Settings::from_stored(
        read_dword(key, REFRESH_VALUE),
        read_dword(key, UNIT_VALUE),
        read_dword(key, THEME_VALUE),
        read_dword(key, RUN_AS_VALUE),
        read_dword(key, MINIMIZE_VALUE),
    )
}

fn read_dword(key: &str, name: &str) -> Option<u32> {
    let subkey = wide(key);
    let value = wide(name);
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated; `data`/`size` describe one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    (status == 0).then_some(data)
}

fn save_to(key: &str, settings: &Settings) -> bool {
    let subkey = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: `subkey` is NUL-terminated and `handle` is a valid out-pointer;
    // the optional class, security and disposition arguments are null.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut handle,
            null_mut(),
        )
    };
    if status != 0 {
        return false;
    }
    let (refresh, unit, theme, run_as, minimize_to) = settings.to_stored();
    let written = [
        (REFRESH_VALUE, refresh),
        (UNIT_VALUE, unit),
        (THEME_VALUE, theme),
        (RUN_AS_VALUE, run_as),
        (MINIMIZE_VALUE, minimize_to),
    ]
    .into_iter()
    .fold(true, |ok, (name, value)| {
        set_dword(handle, name, value) && ok
    });
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    written
}

fn set_dword(handle: HKEY, name: &str, value: u32) -> bool {
    let name = wide(name);
    // SAFETY: `handle` is open for writing, `name` is NUL-terminated and the
    // data pointer covers exactly the 4 bytes given.
    let status = unsafe {
        RegSetValueExW(
            handle,
            name.as_ptr(),
            0,
            REG_DWORD,
            (&raw const value).cast(),
            size_of::<u32>() as u32,
        )
    };
    status == 0
}

fn clear_at(key: &str) -> bool {
    let subkey = wide(key);
    // SAFETY: `subkey` is NUL-terminated; the key has no subkeys.
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, subkey.as_ptr()) };
    status == 0 || status == ERROR_FILE_NOT_FOUND
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{MinimizeTo, RefreshInterval, RunAs, TemperatureUnit, Theme};

    /// A throwaway top-level key per test, so tests never touch the real saved
    /// settings and cannot interfere with each other when run in parallel.
    fn test_key(name: &str) -> String {
        format!("Software\\Hardware Info Test {} {name}", std::process::id())
    }

    #[test]
    fn saved_settings_load_back() {
        let key = test_key("roundtrip");
        let settings = Settings {
            refresh: RefreshInterval::FiveSeconds,
            unit: TemperatureUnit::Fahrenheit,
            theme: Theme::Dark,
            run_as: RunAs::StandardUser,
            minimize_to: MinimizeTo::SystemTray,
        };
        assert!(save_to(&key, &settings));
        assert_eq!(load_from(&key), settings);
        assert!(clear_at(&key));
    }

    #[test]
    fn nothing_saved_loads_the_defaults_and_clear_is_idempotent() {
        let key = test_key("missing");
        assert_eq!(load_from(&key), Settings::default());
        assert!(clear_at(&key));
    }

    #[test]
    fn clear_removes_what_was_saved() {
        let key = test_key("clear");
        let settings = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        assert!(save_to(&key, &settings));
        assert!(clear_at(&key));
        assert_eq!(load_from(&key), Settings::default());
    }
}
