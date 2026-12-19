use super::*;

#[derive(Default)]
struct FakePlatform {
    launch_result: Option<Result<(), HandoffError>>,
    ready_result: Option<Result<(), HandoffError>>,
    commit_result: Option<Result<(), HandoffError>>,
    abort_result: Option<HandoffError>,
    aborted: bool,
    finished: bool,
}

impl HandoffPlatform for FakePlatform {
    type Child = ();

    fn launch(&mut self, _: RunAs, _: HandoffRequest) -> Result<Self::Child, HandoffError> {
        self.launch_result.unwrap_or(Ok(()))?;
        Ok(())
    }

    fn wait_until_ready(
        &mut self,
        _: &mut Self::Child,
        timeout: Duration,
    ) -> Result<(), HandoffError> {
        assert_eq!(timeout, STARTUP_TIMEOUT);
        self.ready_result.unwrap_or(Ok(()))
    }

    fn commit(&mut self, _: &mut Self::Child, _: HandoffRequest) -> Result<(), HandoffError> {
        self.commit_result.unwrap_or(Ok(()))
    }

    fn abort(&mut self, _: Self::Child) -> Option<HandoffError> {
        self.aborted = true;
        self.abort_result
    }

    fn finish(&mut self, _: Self::Child) {
        self.finished = true;
    }
}

fn request() -> HandoffRequest {
    HandoffRequest {
        settings: Settings::default(),
        reset: false,
    }
}

#[test]
fn handoff_arguments_round_trip_only_known_settings() {
    let request = HandoffRequest {
        settings: Settings {
            run_as: RunAs::StandardUser,
            ..Settings::default()
        },
        reset: true,
    };
    let argument = arguments(request);
    assert_eq!(parse_argument(&argument), Some(request));
}

#[test]
fn malformed_handoff_arguments_are_rejected() {
    for argument in [
        "--hardware-info-handoff=1,0,0,99,0,0",
        "--hardware-info-handoff=1,0,0,0,0,2",
        "--hardware-info-handoff=1,0,0,0,0",
        "--hardware-info-handoff=1,0,0,0,0,0,extra",
        "--hardware-info-handoff=C:\\Windows\\notepad.exe",
    ] {
        assert_eq!(parse_argument(argument), None);
    }
}

#[test]
fn cancellation_keeps_the_original_and_never_commits() {
    let mut platform = FakePlatform {
        launch_result: Some(Err(HandoffError::Cancelled)),
        ..FakePlatform::default()
    };

    assert_eq!(
        coordinate(&mut platform, RunAs::Administrator, request()),
        Err(HandoffError::Cancelled)
    );
    assert!(!platform.aborted);
    assert!(!platform.finished);
}

#[test]
fn launch_failure_keeps_the_original() {
    let mut platform = FakePlatform {
        launch_result: Some(Err(HandoffError::LaunchFailed(5))),
        ..FakePlatform::default()
    };

    assert_eq!(
        coordinate(&mut platform, RunAs::StandardUser, request()),
        Err(HandoffError::LaunchFailed(5))
    );
    assert!(!platform.aborted);
    assert!(!platform.finished);
}

#[test]
fn timeout_aborts_the_unready_child_without_committing() {
    let mut platform = FakePlatform {
        ready_result: Some(Err(HandoffError::TimedOut)),
        ..FakePlatform::default()
    };

    assert_eq!(
        coordinate(&mut platform, RunAs::StandardUser, request()),
        Err(HandoffError::TimedOut)
    );
    assert!(platform.aborted);
    assert!(!platform.finished);
}

#[test]
fn commit_failure_rolls_back_the_candidate() {
    let mut platform = FakePlatform {
        commit_result: Some(Err(HandoffError::SettingsWriteFailed(5))),
        ..FakePlatform::default()
    };

    assert_eq!(
        coordinate(&mut platform, RunAs::Administrator, request()),
        Err(HandoffError::SettingsWriteFailed(5))
    );
    assert!(platform.aborted);
    assert!(!platform.finished);
}

#[test]
fn rollback_failure_is_reported_instead_of_hiding_the_settings_error() {
    let mut platform = FakePlatform {
        commit_result: Some(Err(HandoffError::CommitFailed(6))),
        abort_result: Some(HandoffError::SettingsRollbackFailed(5)),
        ..FakePlatform::default()
    };

    assert_eq!(
        coordinate(&mut platform, RunAs::Administrator, request()),
        Err(HandoffError::SettingsRollbackFailed(5))
    );
    assert!(platform.aborted);
    assert!(!platform.finished);
}

#[test]
fn ready_child_commits_before_the_original_is_released() {
    let mut platform = FakePlatform::default();

    assert_eq!(
        coordinate(&mut platform, RunAs::Administrator, request()),
        Ok(())
    );
    assert!(!platform.aborted);
    assert!(platform.finished);
}
