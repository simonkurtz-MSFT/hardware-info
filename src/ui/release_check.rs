//! The window's single, opt-in GitHub request.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use hardware_info::win::wide;
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FAILED_CONNECTION_RETRIES, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_CONNECT_RETRIES, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_FAILED_CONNECTION_RETRIES, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};

const HOST: &str = "api.github.com";
const PATH: &str = "/repos/simonkurtz-MSFT/hardware-info/releases";
const USER_AGENT: &str = "Hardware-Info";
const MAX_RESPONSE: usize = 1024 * 1024;
const TIMEOUT_MS: i32 = 5000;
const DEADLINE: Duration = Duration::from_secs(20);

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self, &'static str> {
        if raw.is_null() {
            Err("Could not initialize the release check.")
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns each successful WinHTTP handle once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

pub fn check() -> Result<Option<String>, &'static str> {
    let deadline = Instant::now() + DEADLINE;
    let agent = wide(USER_AGENT);
    // SAFETY: the terminated agent string lives through this call; direct
    // access avoids proxy authentication and sends no application data.
    let session = Handle::new(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    // SAFETY: session is a live WinHTTP session and each timeout is bounded.
    if unsafe { WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS) } == 0
    {
        return Err("Could not configure the release check.");
    }
    let attempts = 1u32;
    // SAFETY: attempts is a valid DWORD and the session is live.
    if unsafe {
        WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_CONNECT_RETRIES,
            (&raw const attempts).cast(),
            size_of::<u32>() as u32,
        )
    } == 0
    {
        return Err("Could not configure the release-check connection.");
    }
    let retries = WINHTTP_FAILED_CONNECTION_RETRIES {
        dwMaxRetries: 0,
        dwAllowedRetryConditions: 0,
    };
    // SAFETY: retries is a valid WinHTTP structure and the session is live.
    // If the platform cannot enforce this option, fail closed before connecting.
    if unsafe {
        WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_FAILED_CONNECTION_RETRIES,
            (&raw const retries).cast(),
            size_of::<WINHTTP_FAILED_CONNECTION_RETRIES>() as u32,
        )
    } == 0
    {
        return Err("This Windows version cannot enforce the release-check policy.");
    }
    let host = wide(HOST);
    // SAFETY: session is live and host is a fixed terminated string.
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) })?;
    let verb = wide("GET");
    let path = wide(PATH);
    // SAFETY: the connection and fixed terminated strings are live. HTTPS
    // certificate validation is left enabled.
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    let disabled =
        WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
    // SAFETY: `disabled` is a DWORD and the request is live.
    if unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disabled).cast(),
            size_of::<u32>() as u32,
        )
    } == 0
    {
        return Err("Could not enforce release-check privacy settings.");
    }
    // SAFETY: no headers, body or context are supplied.
    if unsafe { WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) } == 0
        // SAFETY: the request is live and the reserved pointer is null.
        || unsafe { WinHttpReceiveResponse(request.0, null_mut()) } == 0
    {
        return Err("The release check could not contact GitHub.");
    }
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: status and size are writable DWORDs and the request is live.
    if unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        )
    } == 0
        || status != 200
    {
        return Err("GitHub did not return a successful release response.");
    }
    let mut response = Vec::new();
    loop {
        if Instant::now() >= deadline {
            return Err("The release check timed out.");
        }
        let mut buffer = [0u8; 8192];
        let mut read = 0u32;
        // SAFETY: the buffer and byte-count pointer are writable and the
        // request is live. WinHTTP never writes more than the given size.
        if unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
        } == 0
        {
            return Err("The release response could not be read.");
        }
        if read == 0 {
            break;
        }
        if response.len() + read as usize > MAX_RESPONSE {
            return Err("The release response was too large.");
        }
        response.extend_from_slice(&buffer[..read as usize]);
    }
    let response =
        std::str::from_utf8(&response).map_err(|_| "The release response was invalid.")?;
    crate::release_data::newest(response, env!("CARGO_PKG_VERSION"))
        .map_err(|_| "The release response was invalid.")
}
