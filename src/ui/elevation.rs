//! Starts this executable in the requested privilege mode and holds the
//! interactive shell token used to return to the logged-on user's profile.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ADJUST_DEFAULT,
    TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION,
    TOKEN_IMPERSONATE, TOKEN_QUERY, TokenElevation, TokenImpersonation, TokenPrimary,
};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::Threading::{
    CreateProcessWithTokenW, GetCurrentProcess, GetProcessId, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL,
};

use hardware_info::win::wide;

use crate::handoff::{self, ChildCleanup, HandoffError};

const MAX_PATH_UNITS: usize = 32_768;

struct OwnedHandle(HANDLE);

// SAFETY: Windows handles are process-wide references and this wrapper moves
// their exclusive ownership between threads without concurrent access.
unsafe impl Send for OwnedHandle {}

impl OwnedHandle {
    fn new(handle: HANDLE) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }

    fn get(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the non-null handle and closes it once.
        unsafe { CloseHandle(self.0) };
    }
}

/// The interactive user's tokens, kept open so registry access can be
/// impersonated and a standard-user process can be started without credentials.
pub struct UserProfile {
    primary: OwnedHandle,
    impersonation: OwnedHandle,
}

impl UserProfile {
    /// Gets the token of the shell in this interactive session.
    pub fn interactive() -> Option<Self> {
        // SAFETY: the shell window has no arguments or output pointers.
        let shell = unsafe { GetShellWindow() };
        if shell.is_null() {
            return None;
        }
        let mut process_id = 0;
        // SAFETY: `process_id` is writable and `shell` is the queried HWND.
        if unsafe { GetWindowThreadProcessId(shell, &mut process_id) } == 0 || process_id == 0 {
            return None;
        }
        // SAFETY: only query access is requested for the process owning the shell window.
        let process = OwnedHandle::new(unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id)
        })?;
        Self::from_process(process.get())
    }

    /// Uses the current process token when no shell token is available.
    pub fn current() -> Option<Self> {
        let mut token = null_mut();
        // SAFETY: the current-process pseudo-handle needs no closing; `token` is writable.
        if unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_DUPLICATE,
                &mut token,
            )
        } == 0
        {
            return None;
        }
        let token = OwnedHandle::new(token)?;
        Self::from_token(token.get())
    }

    fn from_process(process: HANDLE) -> Option<Self> {
        let mut token = null_mut();
        // SAFETY: the handle is the shell process and `token` is a valid out-pointer.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY | TOKEN_DUPLICATE, &mut token) } == 0 {
            return None;
        }
        let token = OwnedHandle::new(token)?;
        Self::from_token(token.get())
    }

    fn from_token(token: HANDLE) -> Option<Self> {
        let impersonation = duplicate_token(
            token,
            TOKEN_QUERY | TOKEN_IMPERSONATE | TOKEN_DUPLICATE,
            TokenImpersonation,
        )?;
        let primary = duplicate_token(
            token,
            TOKEN_QUERY
                | TOKEN_ASSIGN_PRIMARY
                | TOKEN_DUPLICATE
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID,
            TokenPrimary,
        )?;
        Some(Self {
            primary,
            impersonation,
        })
    }

    pub fn is_elevated(&self) -> Option<bool> {
        token_elevated(self.primary.get())
    }

    pub fn impersonation_handle(&self) -> usize {
        self.impersonation.get() as usize
    }

    fn primary_handle(&self) -> HANDLE {
        self.primary.get()
    }

    /// Duplicates both handles for a bounded handoff worker.
    pub fn duplicate(&self) -> Option<Self> {
        Some(Self {
            primary: duplicate_handle(self.primary.get())?,
            impersonation: duplicate_handle(self.impersonation.get())?,
        })
    }
}

pub struct ChildProcess {
    process: OwnedHandle,
    process_id: u32,
}

impl ChildProcess {
    pub fn process_id(&self) -> u32 {
        self.process_id
    }

    pub fn is_running(&self) -> Result<bool, u32> {
        self.wait_for_exit(0).map(|exited| !exited)
    }

    pub fn is_own_executable(&self) -> bool {
        let Some(expected) = own_path_string() else {
            return false;
        };
        let mut buffer = vec![0u16; MAX_PATH_UNITS];
        let mut length = buffer.len() as u32;
        // SAFETY: the process handle is open for query, and `buffer`/`length`
        // describe the writable UTF-16 destination.
        let ok = unsafe {
            QueryFullProcessImageNameW(self.process.get(), 0, buffer.as_mut_ptr(), &mut length)
        };
        if ok == 0 || length as usize > buffer.len() {
            return false;
        }
        buffer.truncate(length as usize);
        String::from_utf16_lossy(&buffer).eq_ignore_ascii_case(&expected)
    }

    pub fn is_elevated(&self) -> Option<bool> {
        let mut token = null_mut();
        // SAFETY: the launched process handle remains open and `token` is writable.
        if unsafe { OpenProcessToken(self.process.get(), TOKEN_QUERY, &mut token) } == 0 {
            return None;
        }
        let token = OwnedHandle::new(token)?;
        token_elevated(token.get())
    }
}

impl ChildCleanup for ChildProcess {
    fn wait_for_exit(&self, timeout_ms: u32) -> Result<bool, u32> {
        // SAFETY: this waits only on the process handle returned by our launch API.
        match unsafe { WaitForSingleObject(self.process.get(), timeout_ms) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            // SAFETY: the wait failed and the error belongs to this thread.
            _ => Err(unsafe { GetLastError() }),
        }
    }

    fn is_own_executable(&self) -> bool {
        ChildProcess::is_own_executable(self)
    }

    fn terminate(&self) -> Result<(), u32> {
        // SAFETY: the retained process handle belongs to the exact child
        // we launched and verified as this executable.
        if unsafe { TerminateProcess(self.process.get(), 1) } == 0 {
            // SAFETY: TerminateProcess just failed on this thread.
            Err(unsafe { GetLastError() })
        } else {
            Ok(())
        }
    }
}

fn duplicate_token(
    token: HANDLE,
    access: u32,
    token_type: windows_sys::Win32::Security::TOKEN_TYPE,
) -> Option<OwnedHandle> {
    let mut duplicated = null_mut();
    // SAFETY: `token` is an open token, `duplicated` is writable, and the
    // requested access/type are fixed by the caller.
    let ok = unsafe {
        DuplicateTokenEx(
            token,
            access,
            null(),
            SecurityImpersonation,
            token_type,
            &mut duplicated,
        )
    };
    (ok != 0).then(|| OwnedHandle::new(duplicated)).flatten()
}

fn duplicate_handle(handle: HANDLE) -> Option<OwnedHandle> {
    let mut duplicate = null_mut();
    // SAFETY: both process handles are the current-process pseudo-handle and
    // `duplicate` is a valid output pointer.
    let ok = unsafe {
        windows_sys::Win32::Foundation::DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &mut duplicate,
            0,
            0,
            windows_sys::Win32::Foundation::DUPLICATE_SAME_ACCESS,
        )
    };
    (ok != 0).then(|| OwnedHandle::new(duplicate)).flatten()
}

fn token_elevated(token: HANDLE) -> Option<bool> {
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0;
    // SAFETY: `token` has query access and the output pointers describe one
    // `TOKEN_ELEVATION`.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    (read != 0 && returned as usize == size_of::<TOKEN_ELEVATION>())
        .then_some(elevation.TokenIsElevated != 0)
}

/// Starts this executable with the UAC `runas` verb and safe, generated
/// settings arguments. Windows still owns the consent or credential prompt.
pub fn start_elevated(owner: usize, arguments: &str) -> Result<ChildProcess, u32> {
    start_elevated_with(owner, arguments, launch_elevated)
}

fn start_elevated_with(
    owner: usize,
    arguments: &str,
    launch: fn(SHELLEXECUTEINFOW) -> Result<HANDLE, u32>,
) -> Result<ChildProcess, u32> {
    let Some(path) = own_path() else {
        // SAFETY: own_path returns None after a failed GetModuleFileNameW call.
        return Err(unsafe { GetLastError() });
    };
    let verb = wide("runas");
    let parameters = wide(arguments);
    // SAFETY: this Windows structure is plain data initialized before use.
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.hwnd = owner as _;
    info.lpVerb = verb.as_ptr();
    info.lpFile = path.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = SW_SHOWNORMAL;

    let Some(process) = OwnedHandle::new(launch(info)?) else {
        return Err(6);
    };
    // SAFETY: `process` is the valid process handle returned by ShellExecuteExW.
    let process_id = unsafe { GetProcessId(process.get()) };
    if process_id == 0 {
        // SAFETY: GetProcessId just failed for the returned process handle.
        return Err(unsafe { GetLastError() });
    }
    Ok(ChildProcess {
        process,
        process_id,
    })
}

fn launch_elevated(info: SHELLEXECUTEINFOW) -> Result<HANDLE, u32> {
    with_elevation_apartment(info, launch_via_shell)
}

fn with_elevation_apartment(
    info: SHELLEXECUTEINFOW,
    launch: fn(SHELLEXECUTEINFOW) -> Result<HANDLE, u32>,
) -> Result<HANDLE, u32> {
    // ShellExecuteEx may use COM shell extensions, so initialize COM on this
    // worker thread before asking the shell to display UAC.
    // SAFETY: this thread has no prior COM initialization; null selects defaults.
    let com_result = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) };
    if com_result < 0 {
        return Err(com_result as u32);
    }
    let result = launch(info);
    // SAFETY: CoInitializeEx succeeded above and is balanced once.
    unsafe { CoUninitialize() };
    result
}

fn launch_via_shell(mut info: SHELLEXECUTEINFOW) -> Result<HANDLE, u32> {
    // SAFETY: all string pointers remain live through the call; ShellExecuteEx
    // receives only this executable, the fixed `runas` verb and generated args.
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        // SAFETY: read the ShellExecuteEx error before uninitializing COM.
        Err(unsafe { GetLastError() })
    } else {
        Ok(info.hProcess)
    }
}

/// Starts this executable with the interactive shell token, which is not
/// elevated. The command line is built from this executable's path and
/// validated numeric settings only.
pub fn start_standard_user(
    profile: &UserProfile,
    arguments: &str,
) -> Result<ChildProcess, HandoffError> {
    handoff::validate_standard_token(profile.is_elevated())?;
    start_standard_user_with(arguments, &|path, command_line, startup, process_info| {
        // SAFETY: the primary token is the interactive shell's, the executable
        // path is this program's own path, and the writable command line contains
        // only quoted path text plus generated numeric settings.
        let ok = unsafe {
            CreateProcessWithTokenW(
                profile.primary_handle(),
                0,
                path.as_ptr(),
                command_line.as_mut_ptr(),
                0,
                null(),
                null(),
                startup,
                process_info,
            )
        };
        if ok == 0 {
            // SAFETY: CreateProcessWithTokenW just failed on this thread.
            Err(unsafe { GetLastError() })
        } else {
            Ok(())
        }
    })
}

type StandardLaunch<'a> =
    dyn Fn(&[u16], &mut [u16], &STARTUPINFOW, &mut PROCESS_INFORMATION) -> Result<(), u32> + 'a;

fn start_standard_user_with(
    arguments: &str,
    launch: &StandardLaunch<'_>,
) -> Result<ChildProcess, HandoffError> {
    let Some(path) = own_path() else {
        // SAFETY: own_path returns None after a failed GetModuleFileNameW call.
        return Err(HandoffError::LaunchFailed(unsafe { GetLastError() }));
    };
    let path_text = String::from_utf16_lossy(&path[..path.len().saturating_sub(1)]);
    let mut command_line = wide(&format!("\"{path_text}\" {arguments}"));
    let startup = standard_startup_info();
    // SAFETY: this Windows structure is plain data and the API fills its handles.
    let mut process_info: PROCESS_INFORMATION = unsafe { zeroed() };
    launch(&path, &mut command_line, &startup, &mut process_info)
        .map_err(HandoffError::StandardLaunchFailed)?;
    // SAFETY: CreateProcessWithTokenW returned this owned thread handle.
    unsafe { CloseHandle(process_info.hThread) };
    let Some(process) = OwnedHandle::new(process_info.hProcess) else {
        return Err(HandoffError::StandardLaunchFailed(6));
    };
    Ok(ChildProcess {
        process,
        process_id: process_info.dwProcessId,
    })
}

fn standard_startup_info() -> STARTUPINFOW {
    // SAFETY: STARTUPINFOW is plain data, and zero means no optional fields.
    let mut startup: STARTUPINFOW = unsafe { zeroed() };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    // A null desktop inherits the caller's desktop and lets Windows grant
    // the token's user access, as required by CreateProcessWithTokenW.
    startup
}

/// Returns the executable's own absolute path as a NUL-terminated UTF-16
/// string, growing the buffer when Windows reports truncation.
fn own_path() -> Option<Vec<u16>> {
    let mut size = 512;
    while size <= MAX_PATH_UNITS {
        let mut buffer = vec![0u16; size];
        // SAFETY: a null module name means this executable, and the buffer is
        // writable for `size` UTF-16 units.
        let length = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
                null_mut(),
                buffer.as_mut_ptr(),
                size as u32,
            )
        };
        match length as usize {
            0 => return None,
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

fn own_path_string() -> Option<String> {
    let path = own_path()?;
    Some(String::from_utf16_lossy(
        &path[..path.len().saturating_sub(1)],
    ))
}

#[cfg(test)]
#[path = "tests/elevation.rs"]
mod tests;

#[cfg(test)]
pub(super) use tests::current_child_fixture;
