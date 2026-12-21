//! The owner's approved, fixed author-website browser handoff.
#![allow(unsafe_code)]

use std::ptr::null;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use hardware_info::win::wide;

use crate::menu::{AUTHOR_WEBSITE_URL, SOURCE_CODE_URL};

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

/// Called only after the About source-code command is explicitly activated.
pub fn open_source_code(owner: HWND) -> Result<(), isize> {
    let verb = wide("open");
    let destination = wide(SOURCE_CODE_URL);
    // SAFETY: both strings are terminated and live through the call. The
    // destination is the fixed HTTPS repository URL, with no parameters.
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

/// Opens only a validated `/releases/tag/<SemVer>` page on this repository.
pub fn open_release(owner: HWND, tag: &str) -> Result<(), isize> {
    if !valid_release_tag(tag) {
        return Err(-1);
    }
    let destination =
        format!("https://github.com/simonkurtz-MSFT/hardware-info/releases/tag/{tag}");
    let verb = wide("open");
    let destination = wide(&destination);
    // SAFETY: strings are NUL-terminated and live through the call; the
    // destination was validated to contain one repository-local SemVer segment.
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

fn valid_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && !tag.contains('/')
        && !tag.contains('?')
        && !tag.contains('#')
        && tag
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '+' | 'v'))
        && parse_tag_semver(tag).is_some()
}

fn parse_tag_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let value = tag.strip_prefix('v').unwrap_or(tag);
    if value.contains('+') {
        return None;
    }
    let value = value.split('-').next().unwrap_or(value);
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}
