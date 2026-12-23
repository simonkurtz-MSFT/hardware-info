use super::*;
use crate::placement::{Bounds, SavedPlacement};
use crate::settings::{
    LabelAlignment, MinimizeTo, RefreshInterval, ReleaseCheckMode, RunAs, TemperatureUnit, Theme,
};
use crate::view::{LayoutColumn, SectionId, SectionLayout};

/// A throwaway top-level key per test, so tests never touch the real saved
/// settings and cannot interfere with each other when run in parallel.
fn test_key(name: &str) -> String {
    format!("Software\\Hardware Info Test {} {name}", std::process::id())
}

// Positive tests
#[test]
fn release_check_modes_persist_and_legacy_opt_ins_migrate_once() {
    let key = test_key("release-check-mode");
    for mode in ReleaseCheckMode::ALL {
        let settings = Settings {
            release_check: mode,
            ..Settings::default()
        };
        assert!(save_to(&key, &settings));
        assert_eq!(load_from(&key).release_check, mode);
    }

    assert!(set_dword_for_test(&key, LEGACY_CHECK_FOR_UPDATES_VALUE, 1));
    assert!(set_dword_for_test(
        &key,
        LEGACY_INCLUDE_PRERELEASES_VALUE,
        1
    ));
    assert!(set_dword_for_test(&key, RELEASE_CHECK_MODE_VALUE, u32::MAX));
    assert_eq!(load_from(&key).release_check, ReleaseCheckMode::Off);

    assert!(clear_at(&key));
    assert!(set_dword_for_test(&key, LEGACY_CHECK_FOR_UPDATES_VALUE, 1));
    assert!(set_dword_for_test(
        &key,
        LEGACY_INCLUDE_PRERELEASES_VALUE,
        1
    ));
    assert_eq!(load_from(&key).release_check, ReleaseCheckMode::PreRelease);
    assert!(save_to(&key, &Settings::default()));
    assert_eq!(load_from(&key).release_check, ReleaseCheckMode::Off);
    assert_eq!(
        read_dword(HKEY_CURRENT_USER, &key, LEGACY_CHECK_FOR_UPDATES_VALUE),
        None
    );
    assert_eq!(
        read_dword(HKEY_CURRENT_USER, &key, LEGACY_INCLUDE_PRERELEASES_VALUE),
        None
    );
    assert!(clear_at(&key));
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
        release_check: ReleaseCheckMode::PreRelease,
        show_unavailable: true,
        label_alignment: LabelAlignment::Right,
    };
    assert!(save_to(&key, &settings));
    assert_eq!(load_from(&key), settings);
    assert!(clear_at(&key));
}

#[test]
fn label_alignment_round_trips_and_invalid_values_fall_back_to_left() {
    let key = test_key("label-alignment");
    let right = Settings {
        label_alignment: LabelAlignment::Right,
        ..Settings::default()
    };
    assert!(save_to(&key, &right));
    assert_eq!(load_from(&key).label_alignment, LabelAlignment::Right);
    assert!(set_dword_for_test(&key, LABEL_ALIGNMENT_VALUE, u32::MAX));
    assert_eq!(load_from(&key).label_alignment, LabelAlignment::Left);
    assert!(clear_at(&key));
}

// Negative tests
#[test]
fn missing_or_invalid_visibility_stays_off_without_discarding_other_settings() {
    let key = test_key("visibility-invalid");
    assert!(!load_from(&key).show_unavailable);
    assert!(set_dword_for_test(&key, THEME_VALUE, 2));
    assert_eq!(
        load_from(&key),
        Settings {
            theme: Theme::Dark,
            ..Settings::default()
        }
    );
    for (stored, expected) in [(0, false), (1, true), (2, false), (u32::MAX, false)] {
        let settings = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        assert!(save_to(&key, &settings));
        assert!(set_dword_for_test(&key, SHOW_UNAVAILABLE_VALUE, stored));
        assert_eq!(
            load_from(&key),
            Settings {
                show_unavailable: expected,
                ..settings
            }
        );
    }
    assert!(clear_at(&key));
    assert!(!load_from(&key).show_unavailable);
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
        show_unavailable: true,
        ..Settings::default()
    };
    assert!(save_to(&key, &settings));
    assert!(save_placement_to(&key, saved_placement()));
    let mut layout = SectionLayout::default();
    assert!(layout.move_before(SectionId::System, SectionId::Processor, false));
    assert!(save_section_layout_to(&key, &layout));
    assert!(clear_at(&key));
    assert_eq!(load_from(&key), Settings::default());
    assert_eq!(load_placement_from(&key), None);
    assert_eq!(load_section_layout_from(&key), SectionLayout::default());
}

// Positive tests
#[test]
fn saved_section_layout_round_trips_order_columns_and_collapsed_states() {
    let key = test_key("section-layout-roundtrip");
    let mut layout = SectionLayout::default();
    assert!(layout.move_before(SectionId::System, SectionId::Processor, false));
    layout.toggle_collapsed(SectionId::Processor);
    assert_eq!(layout.column(SectionId::System), Some(LayoutColumn::Right));
    assert!(save_section_layout_to(&key, &layout));
    let restored = load_section_layout_from(&key);
    assert_eq!(restored, layout);
    assert!(restored.is_collapsed(SectionId::Processor));
    assert!(clear_at(&key));
}

// Negative tests
#[test]
fn missing_or_wrong_type_section_layout_uses_defaults() {
    let key = test_key("section-layout-invalid");
    assert_eq!(load_section_layout_from(&key), SectionLayout::default());
    assert!(set_dword_for_test(&key, SECTION_LAYOUT_VALUE, 42));
    assert_eq!(load_section_layout_from(&key), SectionLayout::default());
    assert!(clear_at(&key));
    assert!(load_section_layout_at(null_mut(), &key).is_err());
}

#[test]
fn oversized_section_layout_is_ignored() {
    let key = test_key("section-layout-oversized");
    let subkey = wide(&key);
    let name = wide(SECTION_LAYOUT_VALUE);
    let mut handle: HKEY = null_mut();
    // SAFETY: the isolated test key is NUL-terminated and `handle` is writable.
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
    assert_eq!(status, 0);

    let value: Vec<u16> = "x"
        .repeat(MAX_SECTION_LAYOUT_BYTES)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `value` remains alive and its byte length exactly describes the
    // initialized UTF-16 REG_SZ buffer passed to the registry.
    let status = unsafe {
        RegSetValueExW(
            handle,
            name.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * size_of::<u16>()) as u32,
        )
    };
    // SAFETY: `handle` was opened above and is closed exactly once.
    unsafe { RegCloseKey(handle) };
    assert_eq!(status, 0);
    assert_eq!(load_section_layout_from(&key), SectionLayout::default());
    assert!(clear_at(&key));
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
    with_current_user(0, KEY_READ, |root| load_placement_at(root, key))
        .expect("read isolated placement fixture")
}

fn save_section_layout_to(key: &str, layout: &SectionLayout) -> bool {
    save_section_layout_at(HKEY_CURRENT_USER, key, layout).is_ok()
}

fn load_section_layout_from(key: &str) -> SectionLayout {
    with_current_user(0, KEY_READ, |root| load_section_layout_at(root, key))
        .expect("read isolated section layout fixture")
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

#[test]
fn invalid_placement_is_rejected_and_registry_errors_are_not_treated_as_missing() {
    let mut invalid = saved_placement();
    invalid.dpi = 0;
    assert_eq!(save_placement(0, invalid), Err(ERROR_INVALID_DATA));

    // A null root cannot name a registry key; this never touches the app key.
    let key = test_key("invalid-root");
    assert!(load_placement_at(null_mut(), &key).is_err());
    assert!(save_placement_at(null_mut(), &key, saved_placement()).is_err());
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
        release_check: ReleaseCheckMode::PreRelease,
        show_unavailable: true,
        label_alignment: LabelAlignment::Left,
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
                run_as: if cfg!(feature = "microsoft-store") {
                    RunAs::StandardUser
                } else {
                    mode
                },
                ..original
            }
        );
    }
    assert!(clear_at(&key));
}

#[test]
fn a_profile_token_reads_the_isolated_key_and_propagates_operation_failure() {
    let key = test_key("impersonated-read");
    let settings = Settings {
        theme: Theme::Dark,
        ..Settings::default()
    };
    assert!(save_to(&key, &settings));
    let profile = crate::elevation::UserProfile::current().expect("duplicate the test token");
    let opened = with_current_user(profile.impersonation_handle(), KEY_READ, |root| {
        Ok(load_at(root, &key))
    });
    let failed = with_current_user(profile.impersonation_handle(), KEY_READ, |_| {
        Err::<(), _>(ERROR_INVALID_DATA)
    });
    assert!(clear_at(&key));
    assert_eq!(opened, Ok(settings));
    assert_eq!(failed, Err(ERROR_INVALID_DATA));
}

#[test]
fn an_unusable_profile_token_never_falls_back_to_the_current_hive() {
    use std::os::windows::io::AsRawHandle;

    let file = std::fs::File::open("NUL").expect("open the Windows null device");
    let result = with_current_user(file.as_raw_handle() as usize, KEY_READ, |_| {
        panic!("an unusable profile token must prevent registry access")
    });
    assert!(Result::<(), _>::is_err(&result));
    assert!(load_number_format(file.as_raw_handle() as usize).is_err());
}
