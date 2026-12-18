//! When the user's "Run as Administrator" setting asks for it, start a copy
//! of this same executable through the Windows UAC prompt.
//!
//! This is the one place the program starts another process, and
//! `tests/privacy.rs` confines it here: exactly one `ShellExecuteW` call, with
//! the `runas` verb, this program's own path and no arguments. It never opens a
//! URL or document and never runs any other program. Elevation grants no
//! network access and nothing is sent anywhere.
#![allow(unsafe_code)]

use std::ptr::{null, null_mut};

use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use hardware_info::win::wide;

/// `ShellExecuteW` returns a value above this on success.
const SHELL_EXECUTE_SUCCESS_ABOVE: usize = 32;
/// Longest path Windows allows, in UTF-16 units.
const MAX_PATH_UNITS: usize = 32_768;

/// The full path of this executable.
fn own_path() -> Option<Vec<u16>> {
    let mut size = 512;
    while size <= MAX_PATH_UNITS {
        let mut buffer = vec![0u16; size];
        // SAFETY: a null module name means this executable, and the buffer is
        // writable for `size` units.
        let length = unsafe { GetModuleFileNameW(null_mut(), buffer.as_mut_ptr(), size as u32) };
        match length as usize {
            0 => return None,
            // The path filled the buffer, so it may have been cut off.
            n if n >= size => size *= 2,
            n => {
                buffer.truncate(n);
                buffer.push(0);
                return Some(buffer);
            }
        }
    }
    None
}

/// Asks Windows to start another copy of this program elevated, which shows
/// the UAC prompt. Returns whether it was started; `false` when the prompt was
/// declined or anything else went wrong, in which case the caller keeps
/// running with the rights it has.
pub fn relaunch_elevated() -> bool {
    let Some(path) = own_path() else {
        return false;
    };
    let verb = wide("runas");
    // SAFETY: the verb and path are NUL-terminated and outlive the call; the
    // owner window, parameters and directory are optional and null.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    result as usize > SHELL_EXECUTE_SUCCESS_ABOVE
}
