use super::*;

// Positive tests
#[test]
fn defaults_match_the_original_behavior() {
    let settings = Settings::default();
    assert_eq!(settings.refresh.seconds(), 1);
    assert_eq!(settings.unit, TemperatureUnit::Celsius);
    assert_eq!(settings.theme, Theme::System);
    assert_eq!(
        settings.run_as,
        if cfg!(feature = "microsoft-store") {
            RunAs::StandardUser
        } else {
            RunAs::Administrator
        }
    );
    assert_eq!(settings.minimize_to, MinimizeTo::Taskbar);
    assert_eq!(settings.release_check, ReleaseCheckMode::Off);
    assert!(!settings.show_unavailable);
    assert_eq!(settings.label_alignment, LabelAlignment::Left);
}

#[test]
fn label_alignment_defaults_and_invalid_values_fall_back_to_left() {
    assert_eq!(
        Settings::from_stored([None, None, None, None, None, None, None, None]).label_alignment,
        LabelAlignment::Left
    );
    assert_eq!(
        Settings::from_stored([None, None, None, None, None, None, None, Some(u32::MAX),])
            .label_alignment,
        LabelAlignment::Left
    );
    assert_eq!(
        Settings::from_stored([None, None, None, None, None, None, None, Some(1)]).label_alignment,
        LabelAlignment::Right
    );
}

#[test]
fn every_choice_survives_a_round_trip() {
    for refresh in RefreshInterval::ALL {
        for unit in TemperatureUnit::ALL {
            for theme in Theme::ALL {
                for run_as in RunAs::ALL {
                    for minimize_to in MinimizeTo::ALL {
                        for release_check in ReleaseCheckMode::ALL {
                            let settings = Settings {
                                refresh,
                                unit,
                                theme,
                                run_as,
                                minimize_to,
                                release_check,
                                show_unavailable: true,
                                label_alignment: LabelAlignment::Right,
                            };
                            assert_eq!(
                                Settings::from_stored(settings.to_stored().map(Some)),
                                settings
                            );
                        }
                    }
                }
            }
        }
    }
}

// Negative tests
#[test]
fn unknown_or_missing_values_fall_back_one_by_one() {
    let restored = Settings::from_stored([
        Some(7),
        Some(1),
        None,
        Some(0),
        Some(1),
        Some(1),
        Some(0),
        None,
    ]);
    assert_eq!(restored.refresh, RefreshInterval::OneSecond);
    assert_eq!(restored.unit, TemperatureUnit::Fahrenheit);
    assert_eq!(restored.theme, Theme::System);
    assert_eq!(restored.run_as, RunAs::StandardUser);
    assert_eq!(restored.minimize_to, MinimizeTo::SystemTray);
    assert_eq!(
        Settings::from_stored([
            None,
            Some(99),
            Some(99),
            Some(99),
            Some(99),
            Some(99),
            Some(99),
            Some(99),
        ]),
        Settings::default()
    );
}

#[test]
fn run_as_is_saved_as_a_yes_or_no_value() {
    let saved = |run_as| {
        Settings {
            run_as,
            ..Settings::default()
        }
        .to_stored()[3]
    };
    assert_eq!(saved(RunAs::Administrator), 1);
    assert_eq!(saved(RunAs::StandardUser), 0);
}

#[test]
fn active_privilege_mode_updates_run_as_and_preserves_other_preferences() {
    let settings = Settings {
        refresh: RefreshInterval::FiveSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        run_as: RunAs::Administrator,
        minimize_to: MinimizeTo::SystemTray,
        release_check: ReleaseCheckMode::PreRelease,
        show_unavailable: true,
        label_alignment: LabelAlignment::Left,
    };
    assert_eq!(
        settings.with_active_mode(false),
        Settings {
            run_as: RunAs::StandardUser,
            ..settings
        }
    );
    assert_eq!(
        settings.with_active_mode(true),
        Settings {
            run_as: if cfg!(feature = "microsoft-store") {
                RunAs::StandardUser
            } else {
                RunAs::Administrator
            },
            ..settings
        }
    );
}

#[test]
fn minimize_to_is_saved_as_a_yes_or_no_value() {
    let saved = |minimize_to| {
        Settings {
            minimize_to,
            ..Settings::default()
        }
        .to_stored()[4]
    };
    assert_eq!(saved(MinimizeTo::SystemTray), 1);
    assert_eq!(saved(MinimizeTo::Taskbar), 0);
}

#[test]
fn release_check_modes_have_stable_stored_values_and_default_off() {
    assert_eq!(Settings::default().release_check, ReleaseCheckMode::Off);
    assert!(!ReleaseCheckMode::Off.is_enabled());
    for (mode, value) in [
        (ReleaseCheckMode::Off, 0),
        (ReleaseCheckMode::Release, 1),
        (ReleaseCheckMode::PreRelease, 2),
    ] {
        assert_eq!(mode.is_enabled(), mode != ReleaseCheckMode::Off);
        let settings = Settings {
            release_check: mode,
            ..Settings::default()
        };
        assert_eq!(settings.to_stored()[5], value);
        assert_eq!(
            Settings::from_stored(settings.to_stored().map(Some)),
            settings
        );
    }
    assert_eq!(
        Settings::from_stored([
            Some(1),
            Some(0),
            Some(0),
            Some(1),
            Some(0),
            Some(99),
            Some(99),
            Some(99),
        ]),
        Settings::default()
    );
}

#[test]
fn legacy_release_settings_migrate_only_explicitly_enabled_checks() {
    assert_eq!(
        ReleaseCheckMode::from_legacy(Some(1), Some(0)),
        ReleaseCheckMode::Release
    );
    assert_eq!(
        ReleaseCheckMode::from_legacy(Some(1), Some(1)),
        ReleaseCheckMode::PreRelease
    );
    for legacy in [(None, None), (Some(0), Some(1)), (Some(99), Some(1))] {
        assert_eq!(
            ReleaseCheckMode::from_legacy(legacy.0, legacy.1),
            ReleaseCheckMode::Off
        );
    }
}

#[test]
fn settings_saved_before_run_as_existed_ask_for_administrator() {
    let restored = Settings::from_stored([Some(2), Some(0), Some(1), None, None, None, None, None]);
    assert_eq!(
        restored.run_as,
        if cfg!(feature = "microsoft-store") {
            RunAs::StandardUser
        } else {
            RunAs::Administrator
        }
    );
    assert_eq!(restored.refresh, RefreshInterval::TwoSeconds);
}

#[cfg(feature = "microsoft-store")]
#[test]
fn store_build_ignores_saved_administrator_mode() {
    assert_eq!(RunAs::ALL, [RunAs::StandardUser]);
    assert_eq!(RunAs::from_elevation(true), RunAs::StandardUser);
    assert!(!RunAs::Administrator.is_active(true));
    let restored = Settings::from_stored([None, None, None, Some(1), None, None, None, None]);
    assert_eq!(restored.run_as, RunAs::StandardUser);
}

#[test]
fn settings_saved_before_the_tray_existed_stay_on_the_taskbar() {
    let restored =
        Settings::from_stored([Some(2), Some(0), Some(1), Some(0), None, None, None, None]);
    assert_eq!(restored.minimize_to, MinimizeTo::Taskbar);
    assert_eq!(restored.run_as, RunAs::StandardUser);
}

#[test]
#[cfg(not(feature = "microsoft-store"))]
fn privilege_transition_is_a_no_op_when_the_requested_mode_is_active() {
    for (requested, elevated) in [(RunAs::Administrator, true), (RunAs::StandardUser, false)] {
        assert_eq!(
            transition_decision(requested, Some(elevated), false),
            TransitionDecision::AlreadyActive
        );
    }
}

#[test]
fn privilege_transition_relaunches_only_when_the_effective_mode_differs() {
    assert_eq!(
        transition_decision(RunAs::Administrator, Some(false), false),
        TransitionDecision::StartHandoff
    );
    assert_eq!(
        transition_decision(RunAs::StandardUser, Some(true), false),
        TransitionDecision::StartHandoff
    );
    assert_eq!(
        transition_decision(RunAs::StandardUser, None, false),
        TransitionDecision::PrivilegeUnknown
    );
}

#[test]
fn handoff_children_never_start_another_transition() {
    assert_eq!(
        transition_decision(RunAs::Administrator, Some(false), true),
        TransitionDecision::HandoffChild
    );
}

#[test]
#[cfg(not(feature = "microsoft-store"))]
fn startup_keeps_relaunch_and_uncommitted_children_hidden() {
    for (requested, active, child, expected) in [
        (
            RunAs::Administrator,
            Some(false),
            false,
            StartupAction::StartHiddenHandoff,
        ),
        (
            RunAs::StandardUser,
            Some(true),
            false,
            StartupAction::StartHiddenHandoff,
        ),
        (RunAs::Administrator, Some(true), false, StartupAction::Show),
        (RunAs::StandardUser, Some(false), false, StartupAction::Show),
        (
            RunAs::Administrator,
            None,
            false,
            StartupAction::ShowWithPrivilegeError,
        ),
        (
            RunAs::Administrator,
            Some(true),
            true,
            StartupAction::WaitForHiddenCommit,
        ),
    ] {
        let action = StartupAction::from_transition(transition_decision(requested, active, child));
        assert_eq!(action, expected);
    }
}

#[test]
fn startup_handoff_reveals_original_only_on_failure_and_only_once() {
    let mut startup = StartupAction::StartHiddenHandoff;
    assert_eq!(startup.handoff_finished(false), HandoffWindowAction::Reveal);
    assert_eq!(startup.handoff_finished(false), HandoffWindowAction::Keep);
    assert_eq!(startup.handoff_finished(true), HandoffWindowAction::Close);
    let mut startup = StartupAction::StartHiddenHandoff;
    assert_eq!(startup.handoff_finished(true), HandoffWindowAction::Close);
}

#[test]
fn fahrenheit_conversion_is_exact_at_known_points() {
    let f = TemperatureUnit::Fahrenheit;
    assert_eq!(f.convert_celsius(0.0), 32.0);
    assert_eq!(f.convert_celsius(100.0), 212.0);
    assert_eq!(f.convert_celsius(-40.0), -40.0);
    assert_eq!(TemperatureUnit::Celsius.convert_celsius(54.7), 54.7);
}

#[test]
fn explicit_themes_ignore_the_windows_setting() {
    assert!(Theme::System.is_dark(true));
    assert!(!Theme::System.is_dark(false));
    assert!(!Theme::Light.is_dark(true));
    assert!(Theme::Dark.is_dark(false));
}
