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
    let (refresh, unit, theme, run_as, minimize_to) = request.settings.to_stored();
    format!(
        "{ARG_PREFIX}{refresh},{unit},{theme},{run_as},{minimize_to},{}",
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
    let [refresh, unit, theme, run_as, minimize_to, reset] = values.as_slice() else {
        return None;
    };
    if *reset > 1 {
        return None;
    }
    let settings = Settings::from_stored(
        Some(*refresh),
        Some(*unit),
        Some(*theme),
        Some(*run_as),
        Some(*minimize_to),
    );
    (settings.to_stored() == (*refresh, *unit, *theme, *run_as, *minimize_to)).then_some(
        HandoffRequest {
            settings,
            reset: *reset == 1,
        },
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffError {
    Cancelled,
    LaunchFailed(u32),
    TimedOut,
    ChildExited,
    PrivilegeMismatch,
    ProfileUnavailable,
    SettingsWriteFailed(u32),
    SettingsRollbackFailed(u32),
    CommitFailed(u32),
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

    fn abort(&mut self, child: Self::Child) -> Option<HandoffError>;
    fn finish(&mut self, child: Self::Child);
}

pub fn coordinate<P: HandoffPlatform>(
    platform: &mut P,
    target: RunAs,
    request: HandoffRequest,
) -> Result<(), HandoffError> {
    let mut child = platform.launch(target, request)?;
    let result = platform
        .wait_until_ready(&mut child, STARTUP_TIMEOUT)
        .and_then(|()| platform.commit(&mut child, request));
    match result {
        Ok(()) => {
            platform.finish(child);
            Ok(())
        }
        Err(error) => Err(platform.abort(child).unwrap_or(error)),
    }
}

#[cfg(test)]
#[path = "tests/handoff.rs"]
mod tests;
