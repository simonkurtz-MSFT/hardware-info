// Positive tests
#[test]
fn menus_keep_both_bar_items_reachable_near_the_bottom_or_on_a_short_screen() {
    let work = Area {
        left: -1200,
        top: 0,
        right: 0,
        bottom: 720,
    };
    let bar = Area {
        left: -260,
        top: 490,
        right: -80,
        bottom: 526,
    };
    for height in [120, 310, 680] {
        let origin = popup_origin((bar.left, bar.bottom), 280, height, work);
        let (x, y) = clear_bar(origin, 280, height, bar, work);
        assert!(
            x >= work.left && x + 280 <= work.right && y >= work.top && y + height <= work.bottom
        );
        assert!(y >= bar.bottom || y + height <= bar.top || x + 280 <= bar.left);
    }
}

use super::*;
use crate::settings::{
    LabelAlignment, MinimizeTo, RefreshInterval, ReleaseCheckMode, RunAs, TemperatureUnit, Theme,
};

fn identity(value: i32) -> i32 {
    value
}

fn checked_labels(settings: &Settings) -> Vec<&'static str> {
    settings_entries(settings)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Choice {
                label,
                checked: true,
                ..
            } => Some(label),
            _ => None,
        })
        .collect()
}

#[test]
fn checks_exactly_the_current_choice_in_each_group() {
    let mut defaults = vec!["Every second", "Celsius (\u{b0}C)", "Match Windows"];
    if !cfg!(feature = "microsoft-store") {
        defaults.push("Administrator");
    }
    defaults.extend(["Taskbar", "Left aligned", "Off"]);
    assert_eq!(checked_labels(&Settings::default()), defaults);
    let changed = Settings {
        refresh: RefreshInterval::FiveSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Dark,
        run_as: RunAs::StandardUser,
        minimize_to: MinimizeTo::SystemTray,
        release_check: ReleaseCheckMode::PreRelease,
        show_unavailable: false,
        label_alignment: LabelAlignment::Right,
    };
    let mut changed_labels = vec!["Every 5 seconds", "Fahrenheit (\u{b0}F)", "Dark"];
    if !cfg!(feature = "microsoft-store") {
        changed_labels.push("Standard user");
    }
    changed_labels.extend(["System tray", "Right aligned", "Pre-release"]);
    assert_eq!(checked_labels(&changed), changed_labels);
}

/// Choosing a row's ID applies exactly that choice: afterwards the same row
/// is the checked one in its group.
#[test]
fn every_entry_id_maps_to_the_setting_it_shows() {
    let current = Settings::default();
    for entry in settings_entries(&current) {
        let Some(id) = entry.id() else { continue };
        if id == ID_TRACK_EXTREMA {
            assert!(settings_for_command(current, id).is_none());
            assert_eq!(tracking_for_command(false, id), Some(true));
            continue;
        }
        let result = settings_for_command(current, id).expect("known id");
        if let Entry::Choice { .. } = entry {
            let applied = settings_entries(&result)
                .into_iter()
                .find(|e| e.id() == Some(id));
            assert!(
                matches!(applied, Some(Entry::Choice { checked: true, .. })),
                "choosing {id} should check it"
            );
        }
    }
}

#[test]
fn low_high_tracking_is_off_by_default_and_toggles_independently() {
    let entries = settings_entries_with_tracking(&Settings::default(), false);
    assert!(entries.iter().any(|entry| matches!(
        entry,
        Entry::Choice {
            id: ID_TRACK_EXTREMA,
            label: "Track low/high readings",
            checked: false
        }
    )));
    assert_eq!(tracking_for_command(false, ID_TRACK_EXTREMA), Some(true));
    assert_eq!(tracking_for_command(true, ID_TRACK_EXTREMA), Some(false));
    assert_eq!(tracking_for_command(false, ID_RESET), None);

    let enabled = settings_entries_with_tracking(&Settings::default(), true);
    assert!(enabled.iter().any(|entry| matches!(
        entry,
        Entry::Choice {
            id: ID_TRACK_EXTREMA,
            checked: true,
            ..
        }
    )));
}

#[test]
fn commands_change_one_setting_and_reset_restores_the_defaults() {
    let current = Settings {
        refresh: RefreshInterval::TwoSeconds,
        unit: TemperatureUnit::Fahrenheit,
        theme: Theme::Light,
        run_as: RunAs::Administrator,
        minimize_to: MinimizeTo::Taskbar,
        release_check: ReleaseCheckMode::Off,
        show_unavailable: true,
        label_alignment: LabelAlignment::Right,
    };
    let dark = settings_for_command(current, ID_THEME + 2).unwrap();
    assert_eq!(dark.theme, Theme::Dark);
    assert_eq!(dark.refresh, current.refresh);
    assert_eq!(dark.unit, current.unit);
    assert_eq!(dark.run_as, current.run_as);
    assert_eq!(dark.minimize_to, current.minimize_to);
    if RunAs::ALL.len() > 1 {
        let standard = settings_for_command(current, ID_RUN_AS + 1).unwrap();
        assert_eq!(standard.run_as, RunAs::StandardUser);
        assert_eq!(standard.theme, current.theme);
    } else {
        assert!(settings_for_command(current, ID_RUN_AS + 1).is_none());
    }
    let tray = settings_for_command(current, ID_MINIMIZE + 1).unwrap();
    assert_eq!(tray.minimize_to, MinimizeTo::SystemTray);
    assert_eq!(tray.run_as, current.run_as);
    for (offset, mode) in ReleaseCheckMode::ALL.into_iter().enumerate() {
        assert_eq!(
            settings_for_command(current, ID_RELEASE_CHECK + offset as u32)
                .unwrap()
                .release_check,
            mode
        );
    }
    assert_eq!(
        settings_for_command(current, ID_RESET),
        Some(Settings::default())
    );
}

// Negative tests
#[test]
fn unavailable_values_toggle_independently_and_reset_to_hidden() {
    let current = Settings {
        unit: TemperatureUnit::Fahrenheit,
        ..Settings::default()
    };
    let enabled = settings_for_command(current, ID_SHOW_UNAVAILABLE).unwrap();
    assert_eq!(
        enabled,
        Settings {
            show_unavailable: true,
            ..current
        }
    );
    assert!(settings_entries(&enabled).iter().any(|entry| matches!(
        entry,
        Entry::Choice { id, checked: true, .. } if *id == ID_SHOW_UNAVAILABLE
    )));
    assert_eq!(
        settings_for_command(enabled, ID_SHOW_UNAVAILABLE),
        Some(current)
    );
    assert!(
        !settings_for_command(enabled, ID_RESET)
            .unwrap()
            .show_unavailable
    );
}

#[test]
fn label_alignment_changes_immediately_and_reset_returns_to_left() {
    let current = Settings::default();
    let right = settings_for_command(current, ID_LABEL_ALIGNMENT + 1).unwrap();
    assert_eq!(right.label_alignment, LabelAlignment::Right);
    assert!(settings_entries(&right).iter().any(|entry| matches!(
            entry,
            Entry::Choice { id, checked: true, .. } if *id == ID_LABEL_ALIGNMENT + 1
    )));
    assert_eq!(
        settings_for_command(right, ID_RESET),
        Some(Settings::default())
    );
}

// Negative tests
#[test]
fn ids_outside_every_group_are_ignored() {
    let current = Settings::default();
    assert_eq!(settings_for_command(current, 0), None);
    assert_eq!(
        settings_for_command(current, ID_REFRESH + RefreshInterval::ALL.len() as u32),
        None
    );
    assert_eq!(
        settings_for_command(current, ID_UNIT + TemperatureUnit::ALL.len() as u32),
        None
    );
    assert_eq!(
        settings_for_command(current, ID_THEME + Theme::ALL.len() as u32),
        None
    );
    assert_eq!(
        settings_for_command(current, ID_RUN_AS + RunAs::ALL.len() as u32),
        None
    );
    assert_eq!(
        settings_for_command(current, ID_MINIMIZE + MinimizeTo::ALL.len() as u32),
        None
    );
}

#[test]
fn rows_stack_from_the_padding_and_can_be_hit_tested() {
    let entries = [
        Entry::Heading("H"),
        Entry::Separator,
        Entry::Command { id: 1, label: "C" },
    ];
    let tops = row_tops(&entries, identity);
    assert_eq!(tops, [6, 36, 47, 81]);
    assert_eq!(popup_height(&tops, identity), 87);
    assert_eq!(row_at(&tops, 5), None, "inside the top padding");
    assert_eq!(row_at(&tops, 6), Some(0));
    assert_eq!(row_at(&tops, 35), Some(0));
    assert_eq!(row_at(&tops, 36), Some(1));
    assert_eq!(row_at(&tops, 80), Some(2));
    assert_eq!(row_at(&tops, 81), None, "inside the bottom padding");
    assert_eq!(row_at(&tops, -3), None);
    assert_eq!(row_at(&[], 0), None);
}

#[test]
fn rows_scale_with_the_display() {
    let double = |value: i32| value * 2;
    let entries = [Entry::Command { id: 1, label: "C" }];
    assert_eq!(row_tops(&entries, double), [12, 80]);
}

#[test]
fn stepping_skips_headings_and_separators_and_wraps() {
    let entries = settings_entries(&Settings::default());
    let first = step(&entries, None, true).unwrap();
    assert!(matches!(entries[first], Entry::Choice { .. }));
    assert_eq!(first, 1, "the heading at 0 is skipped");

    let last = step(&entries, None, false).unwrap();
    assert!(matches!(entries[last], Entry::Command { .. }));
    assert_eq!(step(&entries, Some(last), true), Some(first), "wraps");
    assert_eq!(step(&entries, Some(first), false), Some(last), "wraps");

    // From the last choice of a group, forward crosses the next heading.
    let last_refresh = 3;
    assert_eq!(step(&entries, Some(last_refresh), true), Some(5));
    assert_eq!(step(&entries, Some(5), false), Some(last_refresh));

    // The separator is skipped on the way to "Reset to defaults".
    assert_eq!(step(&entries, Some(last - 2), true), Some(last));
    assert_eq!(step(&[], None, true), None);
    assert_eq!(step(&[Entry::Separator], None, true), None);
}

#[test]
fn the_drop_down_stays_inside_the_work_area() {
    let work = Area {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };
    assert_eq!(popup_origin((100, 50), 250, 400, work), (100, 50));
    assert_eq!(popup_origin((900, 50), 250, 400, work), (750, 50));
    assert_eq!(popup_origin((100, 600), 250, 400, work), (100, 400));
    assert_eq!(popup_origin((100, 50), 250, 900, work), (100, 0));
}

#[test]
fn a_tall_drop_down_is_squeezed_only_as_far_as_needed_and_no_further_than_the_floor() {
    assert_eq!(fit_percent(600, 800), 100, "fits already");
    assert_eq!(fit_percent(600, 600), 100, "fits exactly");
    assert_eq!(fit_percent(800, 600), 75);
    assert_eq!(fit_percent(1000, 600), 70, "never below the floor");
    assert_eq!(fit_percent(600, 0), 100, "no work area known");
    assert_eq!(fit_percent(0, 600), 100);
}

#[test]
fn a_work_area_away_from_the_origin_keeps_the_drop_down_on_its_monitor() {
    // A monitor above and to the right of the primary one has negative
    // and large coordinates; the drop-down must stay on it.
    let work = Area {
        left: 3403,
        top: -2160,
        right: 7243,
        bottom: -60,
    };
    assert_eq!(popup_origin((3600, -2000), 300, 600, work), (3600, -2000));
    assert_eq!(popup_origin((7200, -2000), 300, 600, work), (6943, -2000));
    assert_eq!(popup_origin((3600, -100), 300, 600, work), (3600, -660));
}

#[test]
fn the_bar_items_scale_sit_inside_the_bar_and_do_not_overlap() {
    let settings = bar_item(BarMenu::Settings, identity);
    let about = bar_item(BarMenu::About, identity);
    assert!(settings.left > 0 && settings.right > settings.left);
    assert!(settings.top > 0 && settings.bottom < BAR_HEIGHT);
    assert!(about.left > settings.right, "a gap separates the items");
    assert_eq!((about.top, about.bottom), (settings.top, settings.bottom));
    let double = bar_item(BarMenu::About, |value| value * 2);
    assert_eq!(double.right, about.right * 2);
}

#[test]
fn clicks_find_the_bar_item_under_them() {
    let (settings, about) = (
        bar_item(BarMenu::Settings, identity),
        bar_item(BarMenu::About, identity),
    );
    let y = settings.top + 1;
    assert_eq!(
        bar_menu_at(settings.left, y, identity),
        Some(BarMenu::Settings)
    );
    assert_eq!(bar_menu_at(about.left, y, identity), Some(BarMenu::About));
    assert_eq!(
        bar_menu_at(about.right - 1, y, identity),
        Some(BarMenu::About)
    );
    assert_eq!(bar_menu_at(settings.right, y, identity), None, "the gap");
    assert_eq!(bar_menu_at(about.right, y, identity), None);
    assert_eq!(bar_menu_at(settings.left, BAR_HEIGHT, identity), None);
}

// Positive tests
#[test]
fn pointer_crosses_headings_and_popup_without_leaving_the_connected_surfaces() {
    let popup = Area {
        left: 12,
        top: BAR_HEIGHT,
        right: 260,
        bottom: 500,
    };
    for (x, y, expected) in [
        (20, 10, PointerTarget::Heading(BarMenu::Settings)),
        (110, 10, PointerTarget::Heading(BarMenu::About)),
        (96, 20, PointerTarget::Connected),
        (20, 33, PointerTarget::Connected),
        (20, 36, PointerTarget::Connected),
        (20, 200, PointerTarget::Connected),
    ] {
        assert_eq!(pointer_target(x, y, popup, identity), expected);
    }
    assert_eq!(BarMenu::Settings.adjacent(true), BarMenu::About);
    assert_eq!(BarMenu::Settings.adjacent(false), BarMenu::About);
    assert_eq!(BarMenu::About.adjacent(true), BarMenu::Settings);
}

// Negative tests
#[test]
fn pointer_outside_the_bar_and_popup_is_not_connected() {
    let popup = Area {
        left: 12,
        top: BAR_HEIGHT,
        right: 260,
        bottom: 500,
    };
    for (x, y) in [(11, 33), (180, 10), (11, 36), (260, 100), (20, 500)] {
        assert_eq!(
            pointer_target(x, y, popup, identity),
            PointerTarget::Outside
        );
    }
}

fn texts(entries: &[Entry]) -> Vec<&'static str> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Title(text)
            | Entry::Text(text)
            | Entry::Heading(text)
            | Entry::Command { label: text, .. } => Some(*text),
            _ => None,
        })
        .collect()
}

#[test]
fn about_states_version_developer_repository_and_license_from_the_manifest() {
    let entries = about_entries(ReleaseCheckMode::Release);
    let texts = texts(&entries);
    assert!(texts.contains(&"Hardware Info"));
    assert!(texts.contains(&format!("Version {}", hardware_info::VERSION).as_str()));
    assert!(texts.contains(&"Simon Kurtz"));
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("https://github.com/") && t.ends_with("/hardware-info")),
        "{texts:?}"
    );
    assert!(texts.contains(&"MIT License"));
}

#[test]
fn about_shows_license_and_privacy_as_commands() {
    for mode in [ReleaseCheckMode::Off, ReleaseCheckMode::Release] {
        let entries = about_entries(mode);
        assert!(!entries.iter().any(|entry| matches!(
            entry,
            Entry::Text("Startup checks use the selected release channel.")
        )));
        assert!(entries.ends_with(&[
            Entry::Separator,
            Entry::Command {
                id: ID_PRIVACY_POLICY,
                label: "Privacy Policy",
            },
        ]));
        assert!(entries.contains(&Entry::Command {
            id: ID_LICENSE,
            label: "MIT License",
        }));
        let labels = texts(&entries);
        assert!(!labels.contains(&"Privacy"));
        assert!(!labels.contains(&"Hardware readings stay on this computer."));
        assert!(!labels.contains(&"The policy opens only when selected."));
    }
}

#[test]
fn about_offers_release_check_author_website_and_source_for_mouse_and_keyboard_activation() {
    let entries = about_entries(ReleaseCheckMode::Release);
    let selectable: Vec<_> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.is_selectable())
        .collect();
    assert_eq!(selectable.len(), 5);
    assert!(selectable.iter().any(|(_, entry)| matches!(
        entry,
        Entry::Command {
            id: ID_CHECK_RELEASE,
            label: "Check for a newer release"
        }
    )));
    let (index, entry) = selectable
        .iter()
        .find(|(_, entry)| {
            matches!(
                entry,
                Entry::Command {
                    id: ID_AUTHOR_WEBSITE,
                    ..
                }
            )
        })
        .copied()
        .unwrap();
    assert_eq!(
        *entry,
        Entry::Command {
            id: ID_AUTHOR_WEBSITE,
            label: "https://www.simondoescloud.com",
        }
    );
    assert!(selectable.iter().any(|(_, entry)| matches!(
        entry,
        Entry::Command {
            id: ID_SOURCE_CODE,
            label: SOURCE_CODE_URL,
        }
    )));
    assert!(selectable.iter().any(|(_, entry)| matches!(
        entry,
        Entry::Command {
            id: ID_PRIVACY_POLICY,
            label: "Privacy Policy",
        }
    )));
    assert!(selectable.iter().any(|(_, entry)| matches!(
        entry,
        Entry::Command {
            id: ID_LICENSE,
            label: "MIT License",
        }
    )));
    assert!(matches!(entries[index - 1], Entry::Heading(label) if label.contains("website")));
    assert!(step(&entries, None, true).is_some());
    assert!(step(&entries, None, false).is_some());
    let tops = row_tops(&entries, identity);
    assert_eq!(row_at(&tops, tops[index]), Some(index));
    assert_eq!(entries[index].id(), Some(ID_AUTHOR_WEBSITE));
    assert_eq!(
        settings_for_command(Settings::default(), ID_AUTHOR_WEBSITE),
        None
    );
}

// Positive tests
#[test]
fn last_checked_displays_local_date_and_time_with_seconds() {
    let checked = format_checked_time([2026, 1, 2], [3, 4, 5]);
    let entries = about_entries_with_status(
        &crate::release_check::ReleaseStatus::UpToDate,
        Some(&checked),
        ReleaseCheckMode::Release,
    );
    assert!(entries.iter().any(|entry| matches!(
        entry,
        Entry::TextOwned(text) if text == "Last checked: 2026-01-02 03:04:05"
    )));
}

#[test]
fn newer_release_is_a_selectable_link_in_the_releases_section() {
    let status = crate::release_check::ReleaseStatus::Newer {
        tag: "v2.0.0".to_string(),
        published_at: Some("2026-01-01".to_string()),
    };
    let entries = about_entries_with_status(&status, Some("2026-01-02"), ReleaseCheckMode::Release);
    let releases = entries
        .iter()
        .position(|entry| *entry == Entry::Heading("Releases"))
        .unwrap();
    let developer = entries
        .iter()
        .position(|entry| *entry == Entry::Heading("Developer"))
        .unwrap();
    let link = entries[releases..developer]
        .iter()
        .position(|entry| {
            matches!(
                entry,
                Entry::Link {
                    id: ID_OPEN_RELEASE,
                    ..
                }
            )
        })
        .map(|index| releases + index)
        .unwrap();
    assert_eq!(
        entries[link],
        Entry::Link {
            id: ID_OPEN_RELEASE,
            label: "Version v2.0.0 is available".to_string(),
        }
    );
    assert_eq!(entries[link].id(), Some(ID_OPEN_RELEASE));
    let first = step(&entries, None, true).unwrap();
    assert_eq!(step(&entries, Some(first), true), Some(link));
    assert_eq!(
        entries.len(),
        about_entries(ReleaseCheckMode::Release).len() + 1
    );
}

// Negative tests
#[test]
fn no_release_link_is_shown_without_a_newer_release() {
    use crate::release_check::ReleaseStatus;
    for status in [
        ReleaseStatus::NeverChecked,
        ReleaseStatus::Checking,
        ReleaseStatus::UpToDate,
        ReleaseStatus::Failed("Check failed".to_string()),
    ] {
        let entries = about_entries_with_status(&status, None, ReleaseCheckMode::Release);
        assert!(
            entries
                .iter()
                .all(|entry| entry.id() != Some(ID_OPEN_RELEASE))
        );
        assert!(matches!(entries[2], Entry::Separator));
        let releases = entries
            .iter()
            .position(|entry| *entry == Entry::Heading("Releases"))
            .unwrap();
        let developer = entries
            .iter()
            .position(|entry| *entry == Entry::Heading("Developer"))
            .unwrap();
        assert!(entries[releases..developer].iter().any(|entry| {
            matches!(entry, Entry::TextOwned(text) if text.starts_with("Release status:"))
        }));
        assert!(!entries[releases..developer].iter().any(|entry| matches!(
            entry,
            Entry::Text("GitHub request metadata may be visible.")
        )));
        assert!(entries.iter().all(|entry| !matches!(
            entry,
            Entry::TextOwned(text) if text == "Release status: up to date."
        )));
    }
    let up_to_date =
        about_entries_with_status(&ReleaseStatus::UpToDate, None, ReleaseCheckMode::Release);
    assert!(up_to_date.iter().any(|entry| matches!(
        entry,
        Entry::TextOwned(text) if text == "Release status: up to date"
    )));
}

// Positive tests
#[test]
fn each_bar_menu_opens_its_own_rows_at_its_own_width() {
    let settings = Settings::default();
    assert_eq!(
        BarMenu::Settings.entries(&settings),
        settings_entries(&settings)
    );
    assert_eq!(
        BarMenu::About.entries(&settings),
        about_entries(settings.release_check)
    );
    assert!(BarMenu::About.popup_width() > BarMenu::Settings.popup_width());
    assert_eq!(BarMenu::About.title(), "About");
}

// Negative tests
#[test]
fn release_checks_off_hides_the_manual_check_and_results() {
    let status = crate::release_check::ReleaseStatus::Newer {
        tag: "v2.0.0".to_string(),
        published_at: None,
    };
    let entries =
        about_entries_with_status(&status, Some("2026-01-02 03:04:05"), ReleaseCheckMode::Off);
    assert!(entries.iter().all(|entry| {
        entry.id() != Some(ID_CHECK_RELEASE) && entry.id() != Some(ID_OPEN_RELEASE)
    }));
    assert!(entries.iter().any(|entry| matches!(
        entry,
        Entry::Text("Select Release or Pre-release in Settings to check.")
    )));
    assert!(entries.iter().all(|entry| !matches!(
        entry,
        Entry::TextOwned(text) if text.starts_with("Last checked:")
    )));
}
