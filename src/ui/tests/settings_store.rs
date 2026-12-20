use super::*;
use crate::settings::{MinimizeTo, RefreshInterval, RunAs, TemperatureUnit, Theme};

/// A throwaway top-level key per test, so tests never touch the real saved
/// settings and cannot interfere with each other when run in parallel.
fn test_key(name: &str) -> String {
    format!("Software\\Hardware Info Test {} {name}", std::process::id())
}

// Positive tests
#[test]
fn saved_settings_load_back() {
    let key = test_key("roundtrip");
    let settings = Settings {
        refresh: RefreshInterval::FiveSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        run_as: RunAs::StandardUser,
        minimize_to: MinimizeTo::SystemTray,
    };
    assert!(save_to(&key, &settings));
    assert_eq!(load_from(&key), settings);
    assert!(clear_at(&key));
}

// Negative tests
#[test]
fn nothing_saved_loads_the_defaults_and_clear_is_idempotent() {
    let key = test_key("missing");
    assert_eq!(load_from(&key), Settings::default());
    assert!(clear_at(&key));
}

#[test]
fn clear_removes_what_was_saved() {
    let key = test_key("clear");
    let settings = Settings {
        theme: Theme::Light,
        ..Settings::default()
    };
    assert!(save_to(&key, &settings));
    assert!(clear_at(&key));
    assert_eq!(load_from(&key), Settings::default());
}

#[test]
fn fallback_active_mode_persists_without_losing_other_preferences() {
    let key = test_key("active-mode-fallback");
    let original = Settings {
        refresh: RefreshInterval::FiveSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        run_as: RunAs::Administrator,
        minimize_to: MinimizeTo::SystemTray,
    };
    assert!(save_to(&key, &original));
    for (elevated, mode) in [(false, RunAs::StandardUser), (true, RunAs::Administrator)] {
        let mut current = original;
        let result =
            crate::handoff::remember_active_mode(&mut current, Some(elevated), |settings| {
                if save_to(&key, settings) {
                    crate::handoff::ActiveModePersistence::Saved
                } else {
                    crate::handoff::ActiveModePersistence::Failed(1)
                }
            });
        assert_eq!(result, crate::handoff::ActiveModePersistence::Saved);
        assert_eq!(
            load_from(&key),
            Settings {
                run_as: mode,
                ..original
            }
        );
    }
    assert!(clear_at(&key));
}
