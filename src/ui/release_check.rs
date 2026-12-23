//! Opt-in, bounded WinHTTP release checks for the window.
#![allow(unsafe_code)]

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};

use hardware_info::win::wide;

use crate::settings::ReleaseCheckMode;

const USER_AGENT: &str = "Hardware-Info-Release-Check";
const MAX_RESPONSE: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseStatus {
    NeverChecked,
    Checking,
    Newer {
        tag: String,
        published_at: Option<String>,
    },
    UpToDate,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<Vec<String>>,
}

fn parse_semver(value: &str) -> Option<SemVer> {
    let value = value.strip_prefix('v').unwrap_or(value);
    if value.is_empty() {
        return None;
    }
    let (core, prerelease) = match value.split_once('-') {
        Some((core, prerelease)) => {
            if prerelease.is_empty() || prerelease.contains(['+', ' ']) {
                return None;
            }
            let parts = prerelease
                .split('.')
                .map(str::to_string)
                .collect::<Vec<_>>();
            if parts.iter().any(|part| part.is_empty()) {
                return None;
            }
            (core, Some(parts))
        }
        None => (value, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

fn semver_cmp(left: &SemVer, right: &SemVer) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (
        left.major.cmp(&right.major),
        left.minor.cmp(&right.minor),
        left.patch.cmp(&right.patch),
    ) {
        (Ordering::Equal, Ordering::Equal, Ordering::Equal) => {}
        (other, _, _) if other != Ordering::Equal => return other,
        (_, other, _) if other != Ordering::Equal => return other,
        (_, _, other) => {
            if other != Ordering::Equal {
                return other;
            }
        }
    }
    match (&left.prerelease, &right.prerelease) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => {
            for (left, right) in left.iter().zip(right) {
                let part_cmp = match (left.parse::<u64>(), right.parse::<u64>()) {
                    (Ok(left), Ok(right)) => left.cmp(&right),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => left.cmp(right),
                };
                if part_cmp != Ordering::Equal {
                    return part_cmp;
                }
            }
            left.len().cmp(&right.len())
        }
    }
}

fn json_string(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let start = body.find(&needle)? + needle.len();
    let rest = body[start..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            return Some(value);
        }
        if ch == '\\' {
            match chars.next() {
                Some('"') => value.push('"'),
                Some('\\') => value.push('\\'),
                Some('/') => value.push('/'),
                Some('b') => value.push('\u{8}'),
                Some('f') => value.push('\u{c}'),
                Some('n') => value.push('\n'),
                Some('r') => value.push('\r'),
                Some('t') => value.push('\t'),
                _ => return None,
            }
        } else {
            value.push(ch);
        }
    }
    None
}

fn json_bool(body: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\":");
    let rest = body.split_once(&needle)?.1.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn newest_release(
    body: &str,
    installed: &str,
    mode: ReleaseCheckMode,
) -> Option<(String, Option<String>)> {
    if !mode.is_enabled() {
        return None;
    }
    let installed = parse_semver(installed)?;
    let mut newest = None;
    let mut search_from = 0;
    while let Some(relative) = body[search_from..].find("\"tag_name\":") {
        let object_start = search_from + relative;
        let object_end = body[object_start + 1..]
            .find("\"tag_name\":")
            .map(|offset| object_start + 1 + offset)
            .unwrap_or(body.len());
        let object = &body[object_start..object_end];
        search_from = object_end;
        let tag = json_string(object, "tag_name")?;
        if json_bool(object, "draft") != Some(false) {
            continue;
        }
        if !valid_tag(&tag) {
            continue;
        }
        let version = parse_semver(&tag)?;
        let is_prerelease = version.prerelease.is_some();
        if json_bool(object, "prerelease") != Some(is_prerelease) {
            continue;
        }
        if is_prerelease != (mode == ReleaseCheckMode::PreRelease) {
            continue;
        }
        if semver_cmp(&version, &installed).is_gt()
            && newest
                .as_ref()
                .is_none_or(|(best, _): &(String, Option<String>)| {
                    parse_semver(best).is_none_or(|best| semver_cmp(&version, &best).is_gt())
                })
        {
            newest = Some((tag, json_string(object, "published_at")));
        }
    }
    newest
}

fn valid_tag(tag: &str) -> bool {
    let value = tag.strip_prefix('v').unwrap_or(tag);
    parse_semver(value).is_some()
        && !tag.contains('/')
        && !tag.contains('?')
        && !tag.contains('#')
        && tag
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '+' | 'v'))
}

pub fn check(installed: &str, mode: ReleaseCheckMode) -> Result<ReleaseStatus, String> {
    if !mode.is_enabled() {
        return Err("Release checks are off".to_string());
    }
    // SAFETY: agent is a NUL-terminated fixed string. The returned session handle
    // is closed with every handle released below.
    let session = unsafe {
        WinHttpOpen(
            wide(USER_AGENT).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    };
    if session.is_null() {
        // SAFETY: retrieving the thread error after the failed WinHTTP call.
        return Err(format!("WinHTTP could not start (error {})", unsafe {
            GetLastError()
        }));
    }

    // SAFETY: session is live and both timeout lengths are valid i32 values.
    unsafe {
        WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 10_000);
    }
    let server = wide("api.github.com");
    // SAFETY: server is NUL-terminated and session is live.
    let connection = unsafe { WinHttpConnect(session, server.as_ptr(), 443, 0) };
    if connection.is_null() {
        // SAFETY: session is live and this closes the handle once.
        unsafe { WinHttpCloseHandle(session) };
        // SAFETY: retrieving the thread error after the failed connect call.
        return Err(format!("WinHTTP could not connect (error {})", unsafe {
            GetLastError()
        }));
    }

    let method = wide("GET");
    let path = wide("/repos/simonkurtz-MSFT/hardware-info/releases");
    // SAFETY: all strings are NUL-terminated, session handles are live, and
    // `WINHTTP_FLAG_SECURE` requests HTTPS.
    let request = unsafe {
        WinHttpOpenRequest(
            connection,
            method.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        // SAFETY: both handles are live and are closed exactly once.
        unsafe {
            WinHttpCloseHandle(connection);
            WinHttpCloseHandle(session);
        };
        // SAFETY: retrieving the thread error after the failed request call.
        let error = unsafe { GetLastError() };
        return Err(format!(
            "WinHTTP could not create the request (error {error})"
        ));
    }

    let redirect_policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    // SAFETY: request is live; redirect policy is a fixed u32 value.
    unsafe {
        let _ = WinHttpSetOption(
            request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&raw const redirect_policy).cast(),
            size_of::<u32>() as u32,
        );
    }

    // SAFETY: request is live; all optional lengths and pointers are zero/null
    // for a GET with no body or additional headers.
    // SAFETY: request is live and has no body or additional headers.
    let sent = unsafe { WinHttpSendRequest(request, null(), 0, null_mut(), 0, 0, 0) };
    // SAFETY: request is live after a successful send.
    let received = unsafe { WinHttpReceiveResponse(request, null_mut()) };
    if sent == 0 || received == 0 {
        // SAFETY: retrieving the thread error after the failed WinHTTP call.
        let error = unsafe { GetLastError() };
        // SAFETY: all handles are live and closed exactly once.
        unsafe {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connection);
            WinHttpCloseHandle(session);
        };
        return Err(format!("Release check failed (error {error})"));
    }

    let mut status: u32 = 0;
    let mut status_size = size_of::<u32>() as u32;
    // SAFETY: request is live and the status buffer and length describe it.
    let queried = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut status_size,
            null_mut(),
        )
    };
    if queried == 0 || status != 200 {
        // SAFETY: all handles are live and closed exactly once.
        unsafe {
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connection);
            WinHttpCloseHandle(session);
        };
        return Err(format!(
            "GitHub returned HTTP status {}",
            if status == 0 { 0 } else { status }
        ));
    }

    let mut body = Vec::new();
    loop {
        let mut available = 0u32;
        // SAFETY: request and available are valid live out-pointers.
        if unsafe { WinHttpQueryDataAvailable(request, &mut available) } == 0 {
            break;
        }
        if available == 0 {
            break;
        }
        let remaining = MAX_RESPONSE.saturating_sub(body.len());
        if remaining == 0 {
            break;
        }
        let to_read = (available as usize).min(remaining);
        let old_len = body.len();
        body.resize(old_len + to_read, 0);
        let mut read = 0u32;
        // SAFETY: buffer is writable and exactly `to_read` bytes in size.
        if unsafe {
            WinHttpReadData(
                request,
                body.as_mut_ptr().add(old_len).cast(),
                to_read as u32,
                &mut read,
            )
        } == 0
        {
            body.truncate(old_len);
            break;
        }
        body.truncate(old_len + read as usize);
    }

    // SAFETY: all handles are live and released after the bounded read loop.
    unsafe {
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connection);
        WinHttpCloseHandle(session);
    };
    let body = String::from_utf8(body).map_err(|_| "GitHub returned invalid UTF-8".to_string())?;
    match newest_release(&body, installed, mode) {
        Some((tag, published_at)) => Ok(ReleaseStatus::Newer { tag, published_at }),
        None => Ok(ReleaseStatus::UpToDate),
    }
}

#[cfg(test)]
#[path = "tests/release_check.rs"]
mod tests;
