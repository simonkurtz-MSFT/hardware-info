use super::*;
use crate::settings::{
    LabelAlignment, MinimizeTo, RefreshInterval, ReleaseCheckMode, TemperatureUnit, Theme,
};
use std::cell::RefCell;
use std::collections::VecDeque;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Launch(RunAs, HandoffRequest),
    Wait,
    Commit(HandoffRequest),
    Abort,
    Finish,
}

#[derive(Default)]
struct FakePlatform {
    launch_result: Option<Result<(), HandoffError>>,
    ready_result: Option<Result<(), HandoffError>>,
    commit_result: Option<Result<(), HandoffError>>,
    abort_failures: AbortFailures,
    events: Vec<Event>,
}

impl HandoffPlatform for FakePlatform {
    type Child = ();

    fn launch(&mut self, target: RunAs, request: HandoffRequest) -> Result<(), HandoffError> {
        self.events.push(Event::Launch(target, request));
        self.launch_result.unwrap_or(Ok(()))
    }

    fn wait_until_ready(&mut self, _: &mut (), timeout: Duration) -> Result<(), HandoffError> {
        assert_eq!(timeout, STARTUP_TIMEOUT);
        self.events.push(Event::Wait);
        self.ready_result.unwrap_or(Ok(()))
    }

    fn commit(&mut self, _: &mut (), request: HandoffRequest) -> Result<(), HandoffError> {
        self.events.push(Event::Commit(request));
        self.commit_result.unwrap_or(Ok(()))
    }

    fn abort(&mut self, _: ()) -> AbortFailures {
        self.events.push(Event::Abort);
        self.abort_failures
    }

    fn finish(&mut self, _: ()) {
        self.events.push(Event::Finish);
    }
}

fn request(target: RunAs, reset: bool) -> HandoffRequest {
    HandoffRequest {
        settings: Settings {
            run_as: target,
            ..Settings::default()
        },
        reset,
    }
}

// Positive tests
#[test]
fn every_valid_setting_and_reset_round_trips_through_the_handoff_argument() {
    for refresh in RefreshInterval::ALL {
        for unit in TemperatureUnit::ALL {
            for theme in Theme::ALL {
                for run_as in RunAs::ALL {
                    for minimize_to in MinimizeTo::ALL {
                        for release_check in ReleaseCheckMode::ALL {
                            for reset in [false, true] {
                                let request = HandoffRequest {
                                    settings: Settings {
                                        refresh,
                                        unit,
                                        theme,
                                        run_as,
                                        minimize_to,
                                        release_check,
                                        show_unavailable: reset,
                                        label_alignment: if reset {
                                            LabelAlignment::Right
                                        } else {
                                            LabelAlignment::Left
                                        },
                                    },
                                    reset,
                                };
                                assert_eq!(parse_argument(&arguments(request)), Some(request));
                            }
                        }
                    }
                }
            }
        }
    }
}

// Negative tests
#[test]
fn malformed_handoff_arguments_are_rejected() {
    for argument in [
        "--hardware-info-handoff=1,0,0,0,0,0,0,2,0",
        "--hardware-info-handoff=1,0,0,0,0,0,0,1,2",
        "--hardware-info-handoff=1,0,0,0,0,0,0,1",
        "--hardware-info-handoff=1,0,0,0,0,0,0,1,0,0,0",
        "",
        "--other=1,0,0,0,0,0",
        "--hardware-info-handoff=",
        "--hardware-info-handoff=1,0,0,99,0,0,0,0,0",
        "--hardware-info-handoff=1,0,0,0,0,3,0,0,0",
        "--hardware-info-handoff=1,0,0,0,0,0,2,0,0",
        "--hardware-info-handoff=0,0,0,0,0,0,0,0,0",
        "--hardware-info-handoff=1,2,0,0,0,0,0,0,0",
        "--hardware-info-handoff=1,0,3,0,0,0,0,0,0",
        "--hardware-info-handoff=1,0,0,0,2,0,0,0,0",
        "--hardware-info-handoff=1,0,0,0,0",
        "--hardware-info-handoff=1,0,0,0,0,0,extra",
        "--hardware-info-handoff=1,0,0,0,0,-1",
        "--hardware-info-handoff=4294967296,0,0,0,0,0",
        "--hardware-info-handoff=C:\\Windows\\notepad.exe",
    ] {
        assert_eq!(parse_argument(argument), None, "{argument}");
    }
}

// Positive tests
#[test]
fn successful_transitions_finish_only_after_ready_and_commit() {
    for target in RunAs::ALL {
        for reset in [false, true] {
            let request = request(target, reset);
            let mut platform = FakePlatform::default();
            assert_eq!(coordinate(&mut platform, target, request), Ok(()));
            assert_eq!(
                platform.events,
                [
                    Event::Launch(target, request),
                    Event::Wait,
                    Event::Commit(request),
                    Event::Finish,
                ]
            );
        }
    }
}

// Negative tests
#[test]
fn launch_failures_do_not_wait_commit_abort_or_finish() {
    for target in RunAs::ALL {
        for cause in [
            HandoffError::Cancelled,
            HandoffError::LaunchFailed(5),
            HandoffError::StandardTokenElevated,
            HandoffError::StandardTokenUnknown,
            HandoffError::StandardLaunchFailed(5),
        ] {
            let request = request(target, false);
            let mut platform = FakePlatform {
                launch_result: Some(Err(cause)),
                ..FakePlatform::default()
            };
            assert_eq!(
                coordinate(&mut platform, target, request),
                Err(HandoffFailure::from(cause))
            );
            assert_eq!(platform.events, [Event::Launch(target, request)]);
        }
    }
}

#[test]
fn standard_launch_requires_a_known_unelevated_shell_token() {
    assert_eq!(validate_standard_token(Some(false)), Ok(()));
    assert_eq!(
        validate_standard_token(Some(true)),
        Err(HandoffError::StandardTokenElevated)
    );
    assert_eq!(
        validate_standard_token(None),
        Err(HandoffError::StandardTokenUnknown)
    );
}

#[test]
fn readiness_failures_abort_without_committing_or_finishing() {
    for target in RunAs::ALL {
        for cause in [
            HandoffError::Cancelled,
            HandoffError::TimedOut,
            HandoffError::ChildExited,
            HandoffError::PrivilegeMismatch,
            HandoffError::ProcessCheckFailed(87),
        ] {
            let request = request(target, false);
            let mut platform = FakePlatform {
                ready_result: Some(Err(cause)),
                ..FakePlatform::default()
            };
            assert_eq!(
                coordinate(&mut platform, target, request),
                Err(HandoffFailure::from(cause))
            );
            assert_eq!(
                platform.events,
                [Event::Launch(target, request), Event::Wait, Event::Abort]
            );
        }
    }
}

#[test]
fn commit_failures_abort_and_preserve_the_original_and_rollback_errors() {
    for target in RunAs::ALL {
        for reset in [false, true] {
            for cause in [
                HandoffError::SettingsWriteFailed(5),
                HandoffError::CommitFailed(6),
                HandoffError::CommitTimedOut,
                HandoffError::ChildExitedDuringCommit,
                HandoffError::ChildWindowLost,
                HandoffError::ChildWindowMismatch,
                HandoffError::ProcessCheckFailed(87),
            ] {
                for rollback_error in [None, Some(0), Some(123)] {
                    let request = request(target, reset);
                    let mut platform = FakePlatform {
                        commit_result: Some(Err(cause)),
                        abort_failures: AbortFailures {
                            rollback_error,
                            cleanup_error: None,
                        },
                        ..FakePlatform::default()
                    };
                    assert_eq!(
                        coordinate(&mut platform, target, request),
                        Err(HandoffFailure {
                            cause,
                            rollback_error,
                            cleanup_error: None,
                        })
                    );
                    assert_eq!(
                        platform.events,
                        [
                            Event::Launch(target, request),
                            Event::Wait,
                            Event::Commit(request),
                            Event::Abort
                        ]
                    );
                }
            }
        }
    }
}

#[test]
fn handoff_failures_survive_the_window_message_boundary() {
    assert_eq!(encode_result(Ok(())), (0, 0));
    for cause in [
        HandoffError::Cancelled,
        HandoffError::LaunchFailed(u32::MAX),
        HandoffError::TimedOut,
        HandoffError::ChildExited,
        HandoffError::PrivilegeMismatch,
        HandoffError::ActivePrivilegeUnknown,
        HandoffError::ProfileUnavailable,
        HandoffError::SettingsWriteFailed(5),
        HandoffError::CommitFailed(6),
        HandoffError::CommitTimedOut,
        HandoffError::ChildExitedDuringCommit,
        HandoffError::ChildWindowLost,
        HandoffError::ChildWindowMismatch,
        HandoffError::ProcessCheckFailed(u32::MAX),
        HandoffError::WorkerStartFailed(8),
        HandoffError::UnexpectedResult(254),
        HandoffError::StandardTokenElevated,
        HandoffError::StandardTokenUnknown,
        HandoffError::StandardLaunchFailed(u32::MAX),
    ] {
        for rollback_error in [None, Some(0), Some(u32::MAX)] {
            for cleanup_error in [
                None,
                Some(CleanupError::VerificationFailed),
                Some(CleanupError::Windows(0)),
                Some(CleanupError::Windows(u32::MAX)),
                Some(CleanupError::TimedOut),
            ] {
                let failure = HandoffFailure {
                    cause,
                    rollback_error,
                    cleanup_error,
                };
                let (status, error) = encode_result(Err(failure));
                assert_ne!(status, 0);
                assert_eq!(decode_failure(status, error), failure);
            }
        }
    }
}

#[test]
fn unknown_handoff_result_is_reported_instead_of_misidentified() {
    let failure = decode_failure(254, 0);
    assert_eq!(failure.cause, HandoffError::UnexpectedResult(254));
    let message = failure_message(
        RunAs::Administrator,
        Some(false),
        failure,
        ActiveModePersistence::Saved,
    );
    assert!(message.contains("unexpected restart result (status 254)"));
    assert!(message.contains("retry"));
}

#[test]
fn each_failure_message_identifies_the_failure_and_a_next_step() {
    for (cause, expected) in [
        (HandoffError::Cancelled, "cancelled"),
        (HandoffError::LaunchFailed(234), "error 234"),
        (HandoffError::TimedOut, "ready within 15 seconds"),
        (HandoffError::ChildExited, "before it became ready"),
        (HandoffError::PrivilegeMismatch, "could not verify"),
        (HandoffError::ActivePrivilegeUnknown, "could not determine"),
        (
            HandoffError::ProfileUnavailable,
            "profile token was unavailable",
        ),
        (HandoffError::SettingsWriteFailed(234), "error 234"),
        (HandoffError::CommitFailed(234), "error 234"),
        (
            HandoffError::CommitTimedOut,
            "show its window within 15 seconds",
        ),
        (
            HandoffError::ChildExitedDuringCommit,
            "exited while completing",
        ),
        (
            HandoffError::ChildWindowLost,
            "window closed while completing",
        ),
        (HandoffError::ChildWindowMismatch, "no longer belongs"),
        (HandoffError::ProcessCheckFailed(234), "error 234"),
        (
            HandoffError::WorkerStartFailed(0),
            "did not provide an error code",
        ),
        (HandoffError::WorkerStartFailed(234), "error 234"),
        (HandoffError::UnexpectedResult(254), "status 254"),
        (
            HandoffError::StandardTokenElevated,
            "shell is running elevated",
        ),
        (HandoffError::StandardTokenUnknown, "could not determine"),
        (
            HandoffError::StandardLaunchFailed(5),
            "user token (error 5)",
        ),
    ] {
        let message = failure_message(
            RunAs::Administrator,
            Some(false),
            cause.into(),
            ActiveModePersistence::Saved,
        );
        assert!(message.contains(expected), "{message}");
        assert!(message.contains("retry"), "{message}");
        assert!(message.contains("Standard user"), "{message}");
        assert!(message.contains("Administrator"), "{message}");
        assert!(message.contains("saved for the next start"), "{message}");
    }
}

#[test]
fn diagnostics_preserve_primary_rollback_and_follow_up_errors() {
    let failure = HandoffFailure {
        cause: HandoffError::CommitFailed(6),
        rollback_error: Some(5),
        cleanup_error: None,
    };
    for (persistence, expected) in [
        (ActiveModePersistence::Saved, "afterward succeeded"),
        (ActiveModePersistence::Failed(87), "error 87"),
        (
            ActiveModePersistence::ProfileUnavailable,
            "could not be saved",
        ),
        (ActiveModePersistence::NotApplicable, "could not be saved"),
    ] {
        let message = failure_message(RunAs::StandardUser, Some(true), failure, persistence);
        assert!(message.contains("error 6"), "{message}");
        assert!(message.contains("error 5"), "{message}");
        assert!(message.contains(expected), "{message}");
        assert!(message.contains("Administrator"), "{message}");
        assert!(message.contains("Standard user"), "{message}");
    }
}

#[test]
fn cleanup_failure_is_reported_alongside_primary_and_rollback_failures() {
    for (cleanup_error, expected) in [
        (CleanupError::VerificationFailed, "could not verify"),
        (CleanupError::Windows(32), "error 32"),
        (CleanupError::TimedOut, "did not exit"),
    ] {
        let request = request(RunAs::Administrator, false);
        let mut platform = FakePlatform {
            commit_result: Some(Err(HandoffError::CommitFailed(6))),
            abort_failures: AbortFailures {
                rollback_error: Some(5),
                cleanup_error: Some(cleanup_error),
            },
            ..FakePlatform::default()
        };
        let failure = coordinate(&mut platform, RunAs::Administrator, request).unwrap_err();
        let message = failure_message(
            RunAs::Administrator,
            Some(false),
            failure,
            ActiveModePersistence::Failed(87),
        );
        for text in [
            "error 6",
            "error 5",
            "error 87",
            expected,
            "another Hardware Info window may remain",
        ] {
            assert!(message.contains(text), "{message}");
        }
    }
}

struct FakeCleanup {
    waits: RefCell<VecDeque<Result<bool, u32>>>,
    verified: bool,
    terminate_result: Result<(), u32>,
    operations: RefCell<Vec<&'static str>>,
}

impl ChildCleanup for FakeCleanup {
    fn wait_for_exit(&self, timeout_ms: u32) -> Result<bool, u32> {
        self.operations.borrow_mut().push(match timeout_ms {
            0 => "check",
            1_000 => "wait",
            _ => panic!("unexpected cleanup timeout"),
        });
        self.waits
            .borrow_mut()
            .pop_front()
            .expect("unexpected wait")
    }

    fn is_own_executable(&self) -> bool {
        self.operations.borrow_mut().push("verify");
        self.verified
    }

    fn terminate(&self) -> Result<(), u32> {
        self.operations.borrow_mut().push("terminate");
        self.terminate_result
    }
}

#[test]
fn cleanup_never_terminates_an_unverified_or_already_exited_process() {
    for (waits, verified, expected, operations) in [
        (vec![Ok(true)], true, Ok(()), vec!["wait"]),
        (
            vec![Ok(false), Ok(false)],
            false,
            Err(CleanupError::VerificationFailed),
            vec!["wait", "verify", "check"],
        ),
        (
            vec![Ok(false), Ok(true)],
            false,
            Ok(()),
            vec!["wait", "verify", "check"],
        ),
        (
            vec![Err(6)],
            true,
            Err(CleanupError::Windows(6)),
            vec!["wait"],
        ),
    ] {
        let child = FakeCleanup {
            waits: RefCell::new(waits.into()),
            verified,
            terminate_result: Ok(()),
            operations: RefCell::new(Vec::new()),
        };
        assert_eq!(cleanup_child(&child), expected);
        assert_eq!(*child.operations.borrow(), operations);
    }
}

#[test]
fn cleanup_reports_termination_and_wait_errors_but_accepts_exit_races() {
    for (waits, terminate_result, expected, last_operation) in [
        (vec![Ok(false), Ok(true)], Ok(()), Ok(()), "wait"),
        (
            vec![Ok(false), Ok(false)],
            Ok(()),
            Err(CleanupError::TimedOut),
            "wait",
        ),
        (
            vec![Ok(false), Err(87)],
            Ok(()),
            Err(CleanupError::Windows(87)),
            "wait",
        ),
        (vec![Ok(false), Ok(true)], Err(5), Ok(()), "check"),
        (
            vec![Ok(false), Ok(false)],
            Err(5),
            Err(CleanupError::Windows(5)),
            "check",
        ),
        (
            vec![Ok(false), Err(6)],
            Err(5),
            Err(CleanupError::Windows(5)),
            "check",
        ),
    ] {
        let child = FakeCleanup {
            waits: RefCell::new(waits.into()),
            verified: true,
            terminate_result,
            operations: RefCell::new(Vec::new()),
        };
        assert_eq!(cleanup_child(&child), expected);
        assert_eq!(
            *child.operations.borrow(),
            ["wait", "verify", "terminate", last_operation]
        );
    }
}

#[test]
fn diagnostics_explain_when_active_mode_cannot_be_saved() {
    for (active, persistence, expected) in [
        (
            None,
            ActiveModePersistence::NotApplicable,
            "could not be determined",
        ),
        (
            Some(false),
            ActiveModePersistence::ProfileUnavailable,
            "profile was unavailable",
        ),
        (Some(false), ActiveModePersistence::Failed(32), "error 32"),
    ] {
        let message = failure_message(
            RunAs::Administrator,
            active,
            HandoffError::Cancelled.into(),
            persistence,
        );
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains("active mode was saved"), "{message}");
    }
}

#[test]
#[cfg(not(feature = "microsoft-store"))]
fn failed_transition_remembers_actual_mode_without_changing_other_preferences() {
    for (active, expected) in [(true, RunAs::Administrator), (false, RunAs::StandardUser)] {
        for outcome in [
            ActiveModePersistence::Saved,
            ActiveModePersistence::ProfileUnavailable,
            ActiveModePersistence::Failed(5),
        ] {
            let original = Settings {
                refresh: RefreshInterval::FiveSeconds,
                unit: TemperatureUnit::Fahrenheit,
                theme: Theme::Dark,
                run_as: if active {
                    RunAs::StandardUser
                } else {
                    RunAs::Administrator
                },
                minimize_to: MinimizeTo::SystemTray,
                release_check: ReleaseCheckMode::Release,
                show_unavailable: true,
                label_alignment: LabelAlignment::Right,
            };
            let mut settings = original;
            let mut saved = None;
            let result = remember_active_mode(&mut settings, Some(active), |candidate| {
                saved = Some(*candidate);
                outcome
            });
            let expected = Settings {
                run_as: expected,
                ..original
            };
            assert_eq!(settings, expected);
            assert_eq!(saved, Some(expected));
            assert_eq!(result, outcome);
        }
    }
}

#[test]
fn unknown_active_mode_does_not_change_or_save_settings() {
    let mut settings = Settings::default();
    let original = settings;
    let outcome = remember_active_mode(&mut settings, None, |_| {
        panic!("unknown privilege must not be persisted");
    });
    assert_eq!(outcome, ActiveModePersistence::NotApplicable);
    assert_eq!(settings, original);
}
