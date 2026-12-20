//! The owner's approved browser handoff.
#![allow(unsafe_code)]

use std::ptr::null;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use hardware_info::win::wide;

use crate::menu::AUTHOR_WEBSITE_URL;
use crate::release_version::{REPOSITORY_URL, release_url};

pub enum Destination<'a> {
    Author,
    Repository,
    Installed,
    Newer(&'a str),
}

/// Called only after a link command is explicitly activated.
pub fn open(owner: HWND, link: Destination<'_>) -> Result<(), isize> {
    let url = match link {
        Destination::Author => AUTHOR_WEBSITE_URL.to_owned(),
        Destination::Repository => REPOSITORY_URL.to_owned(),
        Destination::Installed => {
            release_url(concat!("v", env!("CARGO_PKG_VERSION"))).ok_or(0isize)?
        }
        Destination::Newer(tag) => release_url(tag).ok_or(0isize)?,
    };
    let verb = wide("open");
    let destination = wide(&url);
    // SAFETY: both strings are terminated and live through the call. The
    // destination is locally constructed HTTPS, with no parameters or working directory.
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
