//! Small FFI helpers shared by the Windows-specific modules.
#![allow(unsafe_code)]

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_DATA, ERROR_SUCCESS, GetLastError, HANDLE,
};
use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_STHOUSAND,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::number_format::NumberFormat;

/// Reads the calling thread's current user's number-format preferences.
///
/// Returns the Windows error code if a preference is unavailable or invalid.
/// The UI calls this while impersonating its interactive user's profile.
pub fn user_number_format() -> Result<NumberFormat, u32> {
    load_number_format(locale_string)
}

fn load_number_format(
    mut read: impl FnMut(u32) -> Result<String, u32>,
) -> Result<NumberFormat, u32> {
    let thousands = read(LOCALE_STHOUSAND)?;
    let decimal = read(LOCALE_SDECIMAL)?;
    let grouping = read(LOCALE_SGROUPING)?;
    NumberFormat::new(&thousands, &decimal, &grouping).ok_or(ERROR_INVALID_DATA)
}

fn locale_string(kind: u32) -> Result<String, u32> {
    let mut buffer = [0u16; 128];
    // SAFETY: null selects the calling user's locale; buffer is writable for
    // 128 UTF-16 units and the supported kinds return NUL-terminated strings.
    let length = unsafe { GetLocaleInfoEx(null(), kind, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length == 0 {
        // SAFETY: reads the error from the immediately preceding failed call.
        return Err(unsafe { GetLastError() });
    }
    String::from_utf16(&buffer[..length as usize - 1]).map_err(|_| ERROR_INVALID_DATA)
}

/// Whether this process has an elevated token, or `None` if Windows cannot say.
pub fn is_elevated() -> Option<bool> {
    let mut token: HANDLE = null_mut();
    // SAFETY: the process pseudo-handle needs no closing and `token` is writable.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0;
    // SAFETY: the token has query access and the pointer and size describe one TOKEN_ELEVATION.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    // SAFETY: the token was opened above and is closed exactly once.
    unsafe { CloseHandle(token) };
    (read != 0 && returned as usize == size_of::<TOKEN_ELEVATION>())
        .then_some(elevation.TokenIsElevated != 0)
}

/// Encodes `text` as NUL-terminated UTF-16.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads a string value under `HKEY_LOCAL_MACHINE`, or `None` when it is
/// missing, is not a string or does not fit 256 UTF-16 units.
pub fn local_machine_string(subkey: &str, value: &str) -> Option<String> {
    let subkey = wide(subkey);
    let value = wide(value);
    let mut buf = [0u16; 256];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: the strings are NUL-terminated, and `buf`/`size` describe the
    // same writable buffer.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then(|| string_from_wide_buf(&buf))
}

/// Reads a DWORD value under `HKEY_LOCAL_MACHINE`.
pub fn local_machine_dword(subkey: &str, value: &str) -> Option<u32> {
    let subkey = wide(subkey);
    let value = wide(value);
    let mut data: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated; `data`/`size` describe one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

/// Reads a NUL-terminated UTF-16 string.
///
/// # Safety
/// `ptr` must be null or point to a readable, NUL-terminated UTF-16 string.
pub unsafe fn string_from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller guarantees the string is NUL-terminated.
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` elements were just read successfully.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Converts a NUL-terminated UTF-16 buffer into a `String`.
pub fn string_from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(test)]
#[path = "tests/win.rs"]
mod tests;
