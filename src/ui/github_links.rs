//! The owner's approved, fixed author-website browser handoff.
#![allow(unsafe_code)]

use std::ptr::null;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use hardware_info::win::wide;

use crate::menu::AUTHOR_WEBSITE_URL;

/// Called only after the About website command is explicitly activated.
pub fn open_author_website(owner: HWND) -> Result<(), isize> {
    let verb = wide("open");
    let destination = wide(AUTHOR_WEBSITE_URL);
    // SAFETY: both strings are terminated and live through the call. The
    // destination is fixed HTTPS, with no parameters or working directory.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}
