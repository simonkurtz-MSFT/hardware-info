//! Saves the window's settings in one small registry key of the interactive
//! user's profile (`HKEY_CURRENT_USER\Software\Hardware Info`): display
//! preferences, dashboard section order, columns and collapsed states, and the
//! normal window bounds, updated only after user changes and removed by reset.
//! It also reads regional number preferences under the intended user's
//! existing profile scope without saving them.
//!
//! This is the only code in the program that writes anything, and
//! `tests/privacy.rs` keeps registry writes confined to this file. Failures are
//! reported to the user without preventing the window from opening or closing.
#![allow(unsafe_code)]

use std::ptr::{null, null_mut};

use windows_sys::Win32::Security::{ImpersonateLoggedOnUser, RevertToSelf};
#[cfg(test)]
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
use windows_sys::Win32::System::Registry::{
    HKEY, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW,
    RegGetValueW, RegOpenCurrentUser, RegSetValueExW,
};

use crate::placement::{Bounds, SavedPlacement};
use crate::settings::{ReleaseCheckMode, Settings};
use crate::view::SectionLayout;
use hardware_info::win::wide;

const KEY: &str = "Software\\Hardware Info";
const REFRESH_VALUE: &str = "RefreshSeconds";
const UNIT_VALUE: &str = "TemperatureUnit";
const THEME_VALUE: &str = "Theme";
const RUN_AS_VALUE: &str = "RunAsAdministrator";
const MINIMIZE_VALUE: &str = "MinimizeToTray";
const WINDOW_LEFT_VALUE: &str = "WindowLeft";
const WINDOW_TOP_VALUE: &str = "WindowTop";
const WINDOW_WIDTH_VALUE: &str = "WindowWidth";
const WINDOW_HEIGHT_VALUE: &str = "WindowHeight";
const WINDOW_DPI_VALUE: &str = "WindowDpi";
const RELEASE_CHECK_MODE_VALUE: &str = "ReleaseCheckMode";
const LEGACY_CHECK_FOR_UPDATES_VALUE: &str = "CheckForUpdates";
const LEGACY_INCLUDE_PRERELEASES_VALUE: &str = "IncludePrereleases";
const SHOW_UNAVAILABLE_VALUE: &str = "ShowUnavailable";
const SECTION_LAYOUT_VALUE: &str = "SectionLayout";
const LABEL_ALIGNMENT_VALUE: &str = "LabelAlignment";

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_MORE_DATA: u32 = 234;
const ERROR_UNSUPPORTED_TYPE: u32 = 1630;
const DELETE_ACCESS: u32 = 0x0001_0000;
const MAX_SECTION_LAYOUT_BYTES: usize = 1024;

/// The saved settings, or the defaults for anything not saved or not valid.
pub fn load(profile_token: usize) -> Result<Settings, u32> {
    with_current_user(profile_token, KEY_READ, |root| Ok(load_at(root, KEY)))
}

/// Reads regional number preferences from the intended user's profile.
pub fn load_number_format(
    profile_token: usize,
) -> Result<hardware_info::number_format::NumberFormat, u32> {
    with_current_user(profile_token, KEY_READ, |_| {
        hardware_info::win::user_number_format()
    })
}

/// Saves `settings` to the interactive user's profile.
pub fn save(profile_token: usize, settings: &Settings) -> Result<(), u32> {
    with_current_user(profile_token, KEY_WRITE, |root| {
        save_at(root, KEY, settings)
    })
}

/// Loads a valid saved window rectangle, ignoring missing or malformed values.
pub fn load_placement(profile_token: usize) -> Result<Option<SavedPlacement>, u32> {
    with_current_user(profile_token, KEY_READ, |root| load_placement_at(root, KEY))
}

/// Loads the saved section order and collapse states, defaulting when absent or malformed.
pub fn load_section_layout(profile_token: usize) -> Result<SectionLayout, u32> {
    with_current_user(profile_token, KEY_READ, |root| {
        load_section_layout_at(root, KEY)
    })
}

/// Saves stable dashboard section IDs, their order, column placement, and collapse state.
pub fn save_section_layout(profile_token: usize, layout: &SectionLayout) -> Result<(), u32> {
    with_current_user(profile_token, KEY_WRITE, |root| {
        save_section_layout_at(root, KEY, layout)
    })
}

fn load_placement_at(root: HKEY, key: &str) -> Result<Option<SavedPlacement>, u32> {
    let left = read_placement_dword(root, key, WINDOW_LEFT_VALUE)?;
    let top = read_placement_dword(root, key, WINDOW_TOP_VALUE)?;
    let width = read_placement_dword(root, key, WINDOW_WIDTH_VALUE)?;
    let height = read_placement_dword(root, key, WINDOW_HEIGHT_VALUE)?;
    let dpi = read_placement_dword(root, key, WINDOW_DPI_VALUE)?;
    let (Some(left), Some(top), Some(width), Some(height), Some(dpi)) =
        (left, top, width, height, dpi)
    else {
        return Ok(None);
    };
    let saved = SavedPlacement {
        bounds: Bounds {
            x: left as i32,
            y: top as i32,
            width: width as i32,
            height: height as i32,
        },
        dpi,
    };
    Ok(saved.is_valid().then_some(saved))
}

/// Saves only the normal window bounds and the scale used to interpret them.
pub fn save_placement(profile_token: usize, placement: SavedPlacement) -> Result<(), u32> {
    if !placement.is_valid() {
        return Err(ERROR_INVALID_DATA);
    }
    with_current_user(profile_token, KEY_WRITE, |root| {
        save_placement_at(root, KEY, placement)
    })
}

/// Removes everything this program saved from the intended user's profile.
pub fn clear(profile_token: usize) -> Result<(), u32> {
    with_current_user(profile_token, KEY_WRITE | DELETE_ACCESS, |root| {
        clear_from(root, KEY)
    })
}

const ERROR_INVALID_DATA: u32 = 13;

fn with_current_user<T>(
    profile_token: usize,
    access: u32,
    operation: impl FnOnce(HKEY) -> Result<T, u32>,
) -> Result<T, u32> {
    let impersonating = profile_token != 0;
    if impersonating {
        // SAFETY: the profile token is an open impersonation token owned by
        // `UserProfile` for the duration of this call.
        if unsafe { ImpersonateLoggedOnUser(profile_token as _) } == 0 {
            // SAFETY: retrieve the error reported by the failed impersonation call.
            return Err(unsafe { windows_sys::Win32::Foundation::GetLastError() });
        }
    }

    let mut root: HKEY = null_mut();
    // SAFETY: `root` is writable; the API selects the current or impersonated
    // user's hive rather than the process-cached HKEY_CURRENT_USER mapping.
    let status = unsafe { RegOpenCurrentUser(access, &mut root) };
    let result = if status == 0 {
        let result = operation(root);
        // SAFETY: `root` was opened above and is closed exactly once.
        unsafe { RegCloseKey(root) };
        result
    } else {
        Err(status)
    };

    if impersonating {
        // SAFETY: balances the successful ImpersonateLoggedOnUser call above.
        if unsafe { RevertToSelf() } == 0 {
            std::process::abort();
        }
    }
    result
}

#[cfg(test)]
fn load_from(key: &str) -> Settings {
    load_at(HKEY_CURRENT_USER, key)
}

fn load_at(root: HKEY, key: &str) -> Settings {
    // Keep an existing explicit opt-in, but invalid values in the new setting
    // remain Off rather than falling back to the legacy values.
    let release_check = match read_dword_result(root, key, RELEASE_CHECK_MODE_VALUE) {
        Ok(Some(value)) => ReleaseCheckMode::from_stored(value).unwrap_or(ReleaseCheckMode::Off),
        Ok(None) => ReleaseCheckMode::from_legacy(
            read_dword(root, key, LEGACY_CHECK_FOR_UPDATES_VALUE),
            read_dword(root, key, LEGACY_INCLUDE_PRERELEASES_VALUE),
        ),
        Err(_) => ReleaseCheckMode::Off,
    };
    Settings::from_stored([
        read_dword(root, key, REFRESH_VALUE),
        read_dword(root, key, UNIT_VALUE),
        read_dword(root, key, THEME_VALUE),
        read_dword(root, key, RUN_AS_VALUE),
        read_dword(root, key, MINIMIZE_VALUE),
        Some(release_check.stored()),
        read_dword(root, key, SHOW_UNAVAILABLE_VALUE),
        read_dword(root, key, LABEL_ALIGNMENT_VALUE),
    ])
}

fn load_section_layout_at(root: HKEY, key: &str) -> Result<SectionLayout, u32> {
    let subkey = wide(key);
    let value = wide(SECTION_LAYOUT_VALUE);
    let mut buffer = [0u16; MAX_SECTION_LAYOUT_BYTES / size_of::<u16>()];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the strings are NUL-terminated and the initialized buffer
    // advertises its exact writable byte capacity.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match status {
        0 => {
            let size = size as usize;
            if size < size_of::<u16>()
                || size > size_of_val(&buffer)
                || !size.is_multiple_of(size_of::<u16>())
            {
                return Ok(SectionLayout::default());
            }
            let length = size / size_of::<u16>();
            if buffer[length - 1] != 0 || buffer[..length - 1].contains(&0) {
                return Ok(SectionLayout::default());
            }
            let Ok(value) = String::from_utf16(&buffer[..length - 1]) else {
                return Ok(SectionLayout::default());
            };
            Ok(SectionLayout::parse(Some(&value)))
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_MORE_DATA | ERROR_UNSUPPORTED_TYPE => {
            Ok(SectionLayout::default())
        }
        error => Err(error),
    }
}

fn read_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    read_dword_result(root, key, name).ok().flatten()
}

fn read_dword_result(root: HKEY, key: &str, name: &str) -> Result<Option<u32>, u32> {
    let subkey = wide(key);
    let value = wide(name);
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated; `data`/`size` describe one DWORD.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    match status {
        0 => Ok(Some(data)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        error => Err(error),
    }
}

fn read_placement_dword(root: HKEY, key: &str, name: &str) -> Result<Option<u32>, u32> {
    let subkey = wide(key);
    let value = wide(name);
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated; `data`/`size` describe one DWORD.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    match status {
        0 => Ok(Some(data)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_MORE_DATA | ERROR_UNSUPPORTED_TYPE => {
            Ok(None)
        }
        error => Err(error),
    }
}

#[cfg(test)]
fn save_to(key: &str, settings: &Settings) -> bool {
    save_at(HKEY_CURRENT_USER, key, settings).is_ok()
}

fn save_at(root: HKEY, key: &str, settings: &Settings) -> Result<(), u32> {
    let subkey = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: `subkey` is NUL-terminated and `handle` is a valid out-pointer;
    // the optional class, security and disposition arguments are null.
    let status = unsafe {
        RegCreateKeyExW(
            root,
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
        return Err(status);
    }
    let [
        refresh,
        unit,
        theme,
        run_as,
        minimize_to,
        release_check,
        show_unavailable,
        label_alignment,
    ] = settings.to_stored();
    let mut first_error = None;
    let mut release_check_saved = false;
    for (name, value) in [
        (REFRESH_VALUE, refresh),
        (UNIT_VALUE, unit),
        (THEME_VALUE, theme),
        (RUN_AS_VALUE, run_as),
        (MINIMIZE_VALUE, minimize_to),
        (RELEASE_CHECK_MODE_VALUE, release_check),
        (SHOW_UNAVAILABLE_VALUE, show_unavailable),
        (LABEL_ALIGNMENT_VALUE, label_alignment),
    ] {
        match set_dword(handle, name, value) {
            Ok(()) if name == RELEASE_CHECK_MODE_VALUE => release_check_saved = true,
            Ok(()) => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if release_check_saved {
        for name in [
            LEGACY_CHECK_FOR_UPDATES_VALUE,
            LEGACY_INCLUDE_PRERELEASES_VALUE,
        ] {
            if let Err(error) = delete_value(handle, name) {
                first_error.get_or_insert(error);
            }
        }
    }
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    first_error.map_or(Ok(()), Err)
}

fn save_placement_at(root: HKEY, key: &str, placement: SavedPlacement) -> Result<(), u32> {
    let subkey = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: `subkey` is NUL-terminated and `handle` is a valid out-pointer;
    // the optional class, security and disposition arguments are null.
    let status = unsafe {
        RegCreateKeyExW(
            root,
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
        return Err(status);
    }
    let bounds = placement.bounds;
    let values = [
        (WINDOW_LEFT_VALUE, bounds.x as u32),
        (WINDOW_TOP_VALUE, bounds.y as u32),
        (WINDOW_WIDTH_VALUE, bounds.width as u32),
        (WINDOW_HEIGHT_VALUE, bounds.height as u32),
        (WINDOW_DPI_VALUE, placement.dpi),
    ];
    let mut first_error = None;
    for (name, value) in values {
        if let Err(error) = set_dword(handle, name, value) {
            first_error.get_or_insert(error);
        }
    }
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    first_error.map_or(Ok(()), Err)
}

fn save_section_layout_at(root: HKEY, key: &str, layout: &SectionLayout) -> Result<(), u32> {
    let subkey = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: `subkey` is NUL-terminated and `handle` is a valid out-pointer;
    // the optional class, security and disposition arguments are null.
    let status = unsafe {
        RegCreateKeyExW(
            root,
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
        return Err(status);
    }
    let value = layout.encode();
    let value_name = wide(SECTION_LAYOUT_VALUE);
    let value = wide(&value);
    let byte_length = size_of_val(value.as_slice()) as u32;
    // SAFETY: `handle` is open for writing, the strings are NUL-terminated,
    // and `value` includes exactly one trailing NUL in the supplied size.
    let status = unsafe {
        RegSetValueExW(
            handle,
            value_name.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr().cast(),
            byte_length,
        )
    };
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    (status == 0).then_some(()).ok_or(status)
}

fn set_dword(handle: HKEY, name: &str, value: u32) -> Result<(), u32> {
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
    (status == 0).then_some(()).ok_or(status)
}

fn delete_value(handle: HKEY, name: &str) -> Result<(), u32> {
    let name = wide(name);
    // SAFETY: `handle` is open for writing and `name` is NUL-terminated.
    let status = unsafe { RegDeleteValueW(handle, name.as_ptr()) };
    if status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        (status == 0).then_some(()).ok_or(status)
    }
}

#[cfg(test)]
fn clear_at(key: &str) -> bool {
    clear_from(HKEY_CURRENT_USER, key).is_ok()
}

fn clear_from(root: HKEY, key: &str) -> Result<(), u32> {
    let subkey = wide(key);
    // SAFETY: `subkey` is NUL-terminated; the key has no subkeys.
    let status = unsafe { RegDeleteKeyW(root, subkey.as_ptr()) };
    if status == 0 || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(status)
    }
}

#[cfg(test)]
#[path = "tests/settings_store.rs"]
mod tests;
