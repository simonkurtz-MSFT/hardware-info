//! Pure privilege-handoff contracts and coordination helpers.
//!
//! The window's elevation boundary serializes a request in a restricted command
//! line, validates the replacement process and token, and coordinates a
//! coordinated restart. This module describes the wire format and outcome types;
//! actual process creation and token inspection remain in platform-specific
//! helpers in `src/ui/elevation.rs`.

use std::time::Duration;

use crate::settings::{RunAs, Settings};

pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const ARG_PREFIX: &str = "--hardware-info-handoff=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandoffRequest {
    pub settings: Settings,
    pub reset: bool,
}

pub fn arguments(request: HandoffRequest) -> String {
    let [
        refresh,
        unit,
        theme,
        run_as,
        minimize_to,
        check_for_updates,
        include_prereleases,
        show_unavailable,
        label_alignment,
    ] = request.settings.to_stored();
    format!(
        "{ARG_PREFIX}{refresh},{unit},{theme},{run_as},{minimize_to},{check_for_updates},{include_prereleases},{show_unavailable},{label_alignment},{}",
        u8::from(request.reset)
    )
}

pub fn parse_argument(argument: &str) -> Option<HandoffRequest> {
    let values = argument.strip_prefix(ARG_PREFIX)?;
    let values: Vec<u32> = values
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [
        refresh,
        unit,
        theme,
        run_as,
        minimize_to,
        check_for_updates,
        include_prereleases,
        show_unavailable,
        label_alignment,
        reset,
    ] = values.as_slice()
    else {
        return None;
    };
    if *reset > 1 {
        return None;
    }
    let settings = Settings::from_stored([
        Some(*refresh),
        Some(*unit),
        Some(*theme),
        Some(*run_as),
        Some(*minimize_to),
        Some(*check_for_updates),
        Some(*include_prereleases),
        Some(*show_unavailable),
        Some(*label_alignment),
    ]);
    (settings.to_stored()
        == [
            *refresh,
            *unit,
            *theme,
            *run_as,
            *minimize_to,
            *check_for_updates,
            *include_prereleases,
            *show_unavailable,
            *label_alignment,
        ])
    .then_some(HandoffRequest {
        settings,
        reset: *reset == 1,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffError {
    Cancelled,
    LaunchFailed(u32),
    TimedOut,
    ChildExited,
    PrivilegeMismatch,
    ActivePrivilegeUnknown,
    ProfileUnavailable,
    SettingsWriteFailed(u32),
    CommitFailed(u32),
    CommitTimedOut,
    ChildExitedDuringCommit,
    ChildWindowLost,
    ChildWindowMismatch,
    ProcessCheckFailed(u32),
    WorkerStartFailed(u32),
    UnexpectedResult(u32),
    StandardTokenElevated,
    StandardTokenUnknown,
    StandardLaunchFailed(u32),
}

pub fn validate_standard_token(elevated: Option<bool>) -> Result<(), HandoffError> {
    match elevated {
        Some(false) => Ok(()),
        Some(true) => Err(HandoffError::StandardTokenElevated),
        None => Err(HandoffError::StandardTokenUnknown),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandoffFailure {
    pub cause: HandoffError,
    pub rollback_error: Option<u32>,
    pub cleanup_error: Option<CleanupError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupError {
    VerificationFailed,
    Windows(u32),
    TimedOut,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AbortFailures {
    pub rollback_error: Option<u32>,
    pub cleanup_error: Option<CleanupError>,
}

pub trait ChildCleanup {
    fn wait_for_exit(&self, timeout_ms: u32) -> Result<bool, u32>;
    fn is_own_executable(&self) -> bool;
    fn terminate(&self) -> Result<(), u32>;
}

pub fn cleanup_child(child: &impl ChildCleanup) -> Result<(), CleanupError> {
    if child.wait_for_exit(1_000).map_err(CleanupError::Windows)? {
        return Ok(());
    }
    if !child.is_own_executable() {
        if child.wait_for_exit(0) == Ok(true) {
            return Ok(());
        }
        return Err(CleanupError::VerificationFailed);
    }
    if let Err(error) = child.terminate() {
        if child.wait_for_exit(0) == Ok(true) {
            return Ok(());
        }
        return Err(CleanupError::Windows(error));
    }
    match child.wait_for_exit(1_000).map_err(CleanupError::Windows)? {
        true => Ok(()),
        false => Err(CleanupError::TimedOut),
    }
}

impl From<HandoffError> for HandoffFailure {
    fn from(cause: HandoffError) -> Self {
        Self {
            cause,
            rollback_error: None,
            cleanup_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModePersistence {
    NotApplicable,
    Saved,
    ProfileUnavailable,
    Failed(u32),
}

pub fn remember_active_mode(
    settings: &mut Settings,
    active: Option<bool>,
    save: impl FnOnce(&Settings) -> ActiveModePersistence,
) -> ActiveModePersistence {
    let Some(elevated) = active else {
        return ActiveModePersistence::NotApplicable;
    };
    *settings = settings.with_active_mode(elevated);
    save(settings)
}

/// Carries the primary, rollback and cleanup errors in a local window message.
/// Both supported Windows architectures have 64-bit WPARAM and LPARAM values.
pub fn encode_result(result: Result<(), HandoffFailure>) -> (usize, isize) {
    let Err(failure) = result else {
        return (0, 0);
    };
    let (kind, error) = match failure.cause {
        HandoffError::Cancelled => (1, 0),
        HandoffError::LaunchFailed(error) => (2, error),
        HandoffError::TimedOut => (3, 0),
        HandoffError::ChildExited => (4, 0),
        HandoffError::PrivilegeMismatch => (5, 0),
        HandoffError::ProfileUnavailable => (6, 0),
        HandoffError::SettingsWriteFailed(error) => (7, error),
        HandoffError::CommitFailed(error) => (8, error),
        HandoffError::ActivePrivilegeUnknown => (9, 0),
        HandoffError::CommitTimedOut => (10, 0),
        HandoffError::ChildExitedDuringCommit => (11, 0),
        HandoffError::ChildWindowLost => (12, 0),
        HandoffError::ChildWindowMismatch => (13, 0),
        HandoffError::ProcessCheckFailed(error) => (14, error),
        HandoffError::WorkerStartFailed(error) => (15, error),
        HandoffError::UnexpectedResult(error) => (16, error),
        HandoffError::StandardTokenElevated => (17, 0),
        HandoffError::StandardTokenUnknown => (18, 0),
        HandoffError::StandardLaunchFailed(error) => (19, error),
    };
    let rollback = failure
        .rollback_error
        .map_or(0u64, |code| (u64::from(code) << 16) | 0x100);
    let (cleanup_kind, cleanup_code) = match failure.cleanup_error {
        None => (0, 0),
        Some(CleanupError::VerificationFailed) => (1, 0),
        Some(CleanupError::Windows(code)) => (2, code),
        Some(CleanupError::TimedOut) => (3, 0),
    };
    let payload = (u64::from(cleanup_code) << 32) | u64::from(error);
    (
        (rollback | (cleanup_kind << 9) | kind) as usize,
        payload as isize,
    )
}

pub fn decode_failure(status: usize, error: isize) -> HandoffFailure {
    let payload = error as u64;
    let cause_code = payload as u32;
    let cause = match status & 0xff {
        1 => HandoffError::Cancelled,
        2 => HandoffError::LaunchFailed(cause_code),
        3 => HandoffError::TimedOut,
        4 => HandoffError::ChildExited,
        5 => HandoffError::PrivilegeMismatch,
        6 => HandoffError::ProfileUnavailable,
        7 => HandoffError::SettingsWriteFailed(cause_code),
        8 => HandoffError::CommitFailed(cause_code),
        9 => HandoffError::ActivePrivilegeUnknown,
        10 => HandoffError::CommitTimedOut,
        11 => HandoffError::ChildExitedDuringCommit,
        12 => HandoffError::ChildWindowLost,
        13 => HandoffError::ChildWindowMismatch,
        14 => HandoffError::ProcessCheckFailed(cause_code),
        15 => HandoffError::WorkerStartFailed(cause_code),
        16 => HandoffError::UnexpectedResult(cause_code),
        17 => HandoffError::StandardTokenElevated,
        18 => HandoffError::StandardTokenUnknown,
        19 => HandoffError::StandardLaunchFailed(cause_code),
        code => HandoffError::UnexpectedResult(code as u32),
    };
    HandoffFailure {
        cause,
        rollback_error: (status & 0x100 != 0).then_some((status >> 16) as u32),
        cleanup_error: match (status >> 9) & 3 {
            1 => Some(CleanupError::VerificationFailed),
            2 => Some(CleanupError::Windows((payload >> 32) as u32)),
            3 => Some(CleanupError::TimedOut),
            _ => None,
        },
    }
}

pub fn failure_message(
    target: RunAs,
    active: Option<bool>,
    failure: HandoffFailure,
    persistence: ActiveModePersistence,
) -> String {
    let detail = match failure.cause {
        HandoffError::Cancelled => "The restart was cancelled. To retry, select the requested mode and approve the Windows prompt if shown.".to_owned(),
        HandoffError::LaunchFailed(code) => format!(
            "Windows could not start the replacement (error {code}). Check that the executable is accessible and that Windows permits the requested mode, then retry."
        ),
        HandoffError::TimedOut => "The replacement did not become ready within 15 seconds. Close other stalled copies and retry; if the problem persists, restart the Windows session.".to_owned(),
        HandoffError::ChildExited => "The replacement exited before it became ready. Check for any startup error shown by Windows and retry.".to_owned(),
        HandoffError::PrivilegeMismatch => "Windows could not verify the replacement's executable or requested privilege level. Start Hardware Info from the interactive desktop and retry.".to_owned(),
        HandoffError::ActivePrivilegeUnknown => "Windows could not determine the current privilege level, so no restart was attempted. Restart Hardware Info from the interactive desktop and retry.".to_owned(),
        HandoffError::ProfileUnavailable => "The interactive user's profile token was unavailable. Start Hardware Info from the interactive desktop and retry.".to_owned(),
        HandoffError::SettingsWriteFailed(code) => format!(
            "The requested settings could not be saved (Windows error {code}). Check access to your Windows user profile and retry."
        ),
        HandoffError::CommitFailed(code) => format!(
            "The replacement could not complete its startup handoff (Windows error {code}). Restart Hardware Info from the interactive desktop and retry."
        ),
        HandoffError::CommitTimedOut => "The replacement did not show its window within 15 seconds after the handoff. Close other stalled copies and retry.".to_owned(),
        HandoffError::ChildExitedDuringCommit => "The replacement exited while completing the handoff. Check for any startup error shown by Windows and retry.".to_owned(),
        HandoffError::ChildWindowLost => "The replacement window closed while completing the handoff. Check for any startup error shown by Windows and retry.".to_owned(),
        HandoffError::ChildWindowMismatch => "The replacement window no longer belongs to the expected process. Close any extra Hardware Info windows and retry.".to_owned(),
        HandoffError::ProcessCheckFailed(code) => format!(
            "Windows could not check the replacement process (error {code}). Start Hardware Info from the interactive desktop and retry."
        ),
        HandoffError::WorkerStartFailed(0) => "Hardware Info could not start its restart worker, and Windows did not provide an error code. Close other applications if system resources are low, then retry.".to_owned(),
        HandoffError::WorkerStartFailed(code) => format!(
            "Hardware Info could not start its restart worker (Windows error {code}). Close other applications if system resources are low, then retry."
        ),
        HandoffError::UnexpectedResult(code) => format!(
            "Hardware Info received an unexpected restart result (status {code}). Close extra Hardware Info windows and retry."
        ),
        HandoffError::StandardTokenElevated => "The interactive desktop's shell is running elevated, so its token cannot start a standard-user replacement. Sign in to a standard desktop session and retry.".to_owned(),
        HandoffError::StandardTokenUnknown => "Windows could not determine the interactive desktop shell's privilege level. Start Hardware Info from the interactive desktop and retry.".to_owned(),
        HandoffError::StandardLaunchFailed(code) => format!(
            "Windows could not start the replacement with the interactive desktop user token (error {code}). Check that the standard user can read and run the executable and that the desktop is accessible, then retry."
        ),
    };
    let recovery = match (failure.rollback_error, persistence) {
        (Some(code), ActiveModePersistence::Saved) => format!(
            "The first settings rollback failed (Windows error {code}), but saving the active settings afterward succeeded."
        ),
        (Some(code), ActiveModePersistence::Failed(retry)) => format!(
            "Settings rollback failed (Windows error {code}) and saving the active settings also failed (Windows error {retry}). Check access to your Windows user profile; saved preferences may differ."
        ),
        (Some(code), _) => format!(
            "Settings rollback failed (Windows error {code}) and the active settings could not be saved. Check access to your Windows user profile; saved preferences may differ."
        ),
        (None, ActiveModePersistence::Saved) => "The active mode was saved for the next start.".to_owned(),
        (None, ActiveModePersistence::ProfileUnavailable) => "The active mode could not be saved because the interactive user's profile was unavailable. Start from the interactive desktop and retry.".to_owned(),
        (None, ActiveModePersistence::Failed(code)) => format!(
            "The active mode could not be saved for the next start (Windows error {code}). Check access to your Windows user profile."
        ),
        (None, ActiveModePersistence::NotApplicable) => "The active mode could not be determined, so it was not saved for the next start.".to_owned(),
    };
    let cleanup = match failure.cleanup_error {
        None => String::new(),
        Some(error) => {
            let reason = match error {
                CleanupError::VerificationFailed => {
                    "Windows could not verify the replacement process".to_owned()
                }
                CleanupError::Windows(code) => {
                    format!("Windows could not close the replacement process (error {code})")
                }
                CleanupError::TimedOut => {
                    "The replacement process did not exit after being closed".to_owned()
                }
            };
            format!(
                "\n\n{reason}; another Hardware Info window may remain. Close that extra window before retrying."
            )
        }
    };
    let effective = match active {
        Some(true) => "Administrator",
        Some(false) => "Standard user",
        None => "an unknown privilege level",
    };
    format!(
        "{detail}\n\n{recovery}{cleanup}\n\nHardware Info remains open as {effective}. The requested mode was {}.",
        target.menu_label()
    )
}

pub trait HandoffPlatform {
    type Child;

    fn launch(
        &mut self,
        target: RunAs,
        request: HandoffRequest,
    ) -> Result<Self::Child, HandoffError>;

    fn wait_until_ready(
        &mut self,
        child: &mut Self::Child,
        timeout: Duration,
    ) -> Result<(), HandoffError>;

    fn commit(
        &mut self,
        child: &mut Self::Child,
        request: HandoffRequest,
    ) -> Result<(), HandoffError>;

    fn abort(&mut self, child: Self::Child) -> AbortFailures;
    fn finish(&mut self, child: Self::Child);
}

pub fn coordinate<P: HandoffPlatform>(
    platform: &mut P,
    target: RunAs,
    request: HandoffRequest,
) -> Result<(), HandoffFailure> {
    let mut child = platform
        .launch(target, request)
        .map_err(HandoffFailure::from)?;
    let result = platform
        .wait_until_ready(&mut child, STARTUP_TIMEOUT)
        .and_then(|()| platform.commit(&mut child, request));
    match result {
        Ok(()) => {
            platform.finish(child);
            Ok(())
        }
        Err(cause) => {
            let failures = platform.abort(child);
            Err(HandoffFailure {
                cause,
                rollback_error: failures.rollback_error,
                cleanup_error: failures.cleanup_error,
            })
        }
    }
}

#[cfg(test)]
#[path = "tests/handoff.rs"]
mod tests;
