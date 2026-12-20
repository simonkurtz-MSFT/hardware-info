use super::*;
use crate::placement::{Bounds, SavedPlacement};
use crate::settings::{MinimizeTo, RefreshInterval, RunAs, TemperatureUnit, Theme};

/// A throwaway top-level key per test, so tests never touch the real saved
/// settings and cannot interfere with each other when run in parallel.
fn test_key(name: &str) -> String {
    format!("Software\\Hardware Info Test {} {name}", std::process::id())
}

#[test]
fn saved_settings_load_back() {
    let key = test_key("roundtrip");
    let settings = Settings {
        refresh: RefreshInterval::FiveSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        run_as: RunAs::StandardUser,
        minimize_to: MinimizeTo::SystemTray,
        check_for_updates: true,
    };
    assert!(save_to(&key, &settings));
    assert_eq!(load_from(&key), settings);
    assert!(clear_at(&key));
}

#[test]
fn nothing_saved_loads_the_defaults_and_clear_is_idempotent() {
    let key = test_key("missing");
    assert_eq!(load_from(&key), Settings::default());
    assert!(clear_at(&key));
}

#[test]
fn release_opt_in_requires_exactly_one_and_reset_disables_it() {
    let key = test_key("release-opt-in");
    for (stored, expected) in [(0, false), (1, true), (2, false), (u32::MAX, false)] {
        assert!(set_dword_for_test(&key, CHECK_FOR_UPDATES_VALUE, stored));
        let settings = load_from(&key);
        assert_eq!(settings.check_for_updates, expected);
        let mut gate = crate::settings::StartupReleaseGate::new(settings.check_for_updates);
        let mut requests = 0;
        for _ in 0..2 {
            if gate.take() {
                requests += 1;
            }
        }
        assert_eq!(requests, usize::from(expected));
    }
    assert!(clear_at(&key));
    assert!(!crate::settings::StartupReleaseGate::new(load_from(&key).check_for_updates).take());
}

#[test]
fn release_opt_in_ignores_a_non_dword_value() {
    let key = test_key("release-wrong-type");
    assert!(set_dword_for_test(&key, CHECK_FOR_UPDATES_VALUE, 1));
    let subkey = wide(&key);
    let mut handle: HKEY = null_mut();
    // SAFETY: the test key exists and handle is a writable output pointer.
    let opened = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut handle,
            null_mut(),
        )
    };
    assert_eq!(opened, 0);
    let name = wide(CHECK_FOR_UPDATES_VALUE);
    let text = wide("1");
    // SAFETY: the handle is open for writing, the name is terminated, and the
    // data pointer covers exactly the string's byte length.
    let status = unsafe {
        RegSetValueExW(
            handle,
            name.as_ptr(),
            0,
            windows_sys::Win32::System::Registry::REG_SZ,
            text.as_ptr().cast(),
            (text.len() * size_of::<u16>()) as u32,
        )
    };
    // SAFETY: the handle was opened above and is closed once.
    unsafe { RegCloseKey(handle) };
    assert_eq!(status, 0);
    assert!(!crate::settings::StartupReleaseGate::new(load_from(&key).check_for_updates).take());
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
    assert!(save_placement_to(&key, saved_placement()));
    assert!(clear_at(&key));
    assert_eq!(load_from(&key), Settings::default());
    assert_eq!(load_placement_from(&key), None);
}

fn saved_placement() -> SavedPlacement {
    SavedPlacement {
        bounds: Bounds {
            x: -1200,
            y: 80,
            width: 900,
            height: 700,
        },
        dpi: 144,
    }
}

fn save_placement_to(key: &str, placement: SavedPlacement) -> bool {
    save_placement_at(HKEY_CURRENT_USER, key, placement).is_ok()
}

fn load_placement_from(key: &str) -> Option<SavedPlacement> {
    let left = read_placement_dword(HKEY_CURRENT_USER, key, WINDOW_LEFT_VALUE).ok()??;
    let top = read_placement_dword(HKEY_CURRENT_USER, key, WINDOW_TOP_VALUE).ok()??;
    let width = read_placement_dword(HKEY_CURRENT_USER, key, WINDOW_WIDTH_VALUE).ok()??;
    let height = read_placement_dword(HKEY_CURRENT_USER, key, WINDOW_HEIGHT_VALUE).ok()??;
    let dpi = read_placement_dword(HKEY_CURRENT_USER, key, WINDOW_DPI_VALUE).ok()??;
    let saved = SavedPlacement {
        bounds: Bounds {
            x: left as i32,
            y: top as i32,
            width: width as i32,
            height: height as i32,
        },
        dpi,
    };
    saved.is_valid().then_some(saved)
}

#[test]
fn saved_placement_round_trips_signed_coordinates_and_dpi() {
    let key = test_key("placement-roundtrip");
    let placement = saved_placement();
    assert!(save_placement_to(&key, placement));
    assert_eq!(load_placement_from(&key), Some(placement));
    assert!(clear_at(&key));
}

#[test]
fn incomplete_or_corrupt_placement_is_ignored() {
    let key = test_key("placement-corrupt");
    assert_eq!(load_placement_from(&key), None);
    assert!(save_placement_to(&key, saved_placement()));
    assert!(set_dword_for_test(&key, WINDOW_WIDTH_VALUE, 0));
    assert_eq!(load_placement_from(&key), None);
    assert!(clear_at(&key));
}

fn set_dword_for_test(key: &str, name: &str, value: u32) -> bool {
    let subkey = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: test key is NUL-terminated and `handle` is a valid out-pointer.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut handle,
            null_mut(),
        )
    };
    if status != 0 {
        return false;
    }
    let result = set_dword(handle, name, value).is_ok();
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    result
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
        check_for_updates: true,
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
