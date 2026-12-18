//! The Settings menu as data and geometry, kept free of any drawing or window
//! code so its behavior can be unit tested.

use crate::settings::{RefreshInterval, RunAs, Settings, TemperatureUnit, Theme};
use crate::view::Area;

/// Menu command IDs: each group is a contiguous run, one ID per choice in the
/// order of the settings' `ALL`.
const ID_REFRESH: u32 = 1100;
const ID_UNIT: u32 = 1200;
const ID_THEME: u32 = 1300;
const ID_RUN_AS: u32 = 1400;
pub const ID_RESET: u32 = 1900;

/// Height of the menu bar across the top of the window, in 96-DPI pixels.
pub const BAR_HEIGHT: i32 = 36;
const BAR_ITEM_LEFT: i32 = 12;
const BAR_ITEM_WIDTH: i32 = 84;
const BAR_ITEM_INSET: i32 = 4;
/// Width of the drop-down, in 96-DPI pixels.
pub const POPUP_WIDTH: i32 = 248;
const POPUP_PADDING: i32 = 6;

/// One row of the drop-down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Names the group of choices below it.
    Heading(&'static str),
    Separator,
    /// One of several mutually exclusive choices.
    Choice {
        id: u32,
        label: &'static str,
        checked: bool,
    },
    Command {
        id: u32,
        label: &'static str,
    },
}

impl Entry {
    pub fn id(&self) -> Option<u32> {
        match self {
            Self::Choice { id, .. } | Self::Command { id, .. } => Some(*id),
            Self::Heading(_) | Self::Separator => None,
        }
    }

    pub fn is_selectable(&self) -> bool {
        self.id().is_some()
    }

    /// Row height in 96-DPI pixels.
    fn height(&self) -> i32 {
        match self {
            Self::Heading(_) => 30,
            Self::Separator => 11,
            Self::Choice { .. } | Self::Command { .. } => 34,
        }
    }
}

/// The drop-down for `settings`: each group of choices under its heading, with
/// the current choice checked, then "Reset to defaults".
pub fn settings_entries(settings: &Settings) -> Vec<Entry> {
    let mut entries = vec![Entry::Heading("Refresh interval")];
    entries.extend(
        RefreshInterval::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| Entry::Choice {
                id: ID_REFRESH + i as u32,
                label: v.menu_label(),
                checked: *v == settings.refresh,
            }),
    );
    entries.push(Entry::Heading("Temperature unit"));
    entries.extend(
        TemperatureUnit::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| Entry::Choice {
                id: ID_UNIT + i as u32,
                label: v.menu_label(),
                checked: *v == settings.unit,
            }),
    );
    entries.push(Entry::Heading("Theme"));
    entries.extend(Theme::ALL.iter().enumerate().map(|(i, v)| Entry::Choice {
        id: ID_THEME + i as u32,
        label: v.menu_label(),
        checked: *v == settings.theme,
    }));
    entries.push(Entry::Heading("Run as (at next start)"));
    entries.extend(RunAs::ALL.iter().enumerate().map(|(i, v)| Entry::Choice {
        id: ID_RUN_AS + i as u32,
        label: v.menu_label(),
        checked: *v == settings.run_as,
    }));
    entries.push(Entry::Separator);
    entries.push(Entry::Command {
        id: ID_RESET,
        label: "Reset to defaults",
    });
    entries
}

/// The settings that result from choosing menu item `id`, or `None` for an ID
/// that is not a settings choice.
pub fn settings_for_command(current: Settings, id: u32) -> Option<Settings> {
    let index = |first: u32, count: usize| {
        id.checked_sub(first)
            .map(|offset| offset as usize)
            .filter(|offset| *offset < count)
    };
    if id == ID_RESET {
        return Some(Settings::default());
    }
    if let Some(i) = index(ID_REFRESH, RefreshInterval::ALL.len()) {
        return Some(Settings {
            refresh: RefreshInterval::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_UNIT, TemperatureUnit::ALL.len()) {
        return Some(Settings {
            unit: TemperatureUnit::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_THEME, Theme::ALL.len()) {
        return Some(Settings {
            theme: Theme::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_RUN_AS, RunAs::ALL.len()) {
        return Some(Settings {
            run_as: RunAs::ALL[i],
            ..current
        });
    }
    None
}

/// The clickable "Settings" item in the bar, in client pixels.
pub fn bar_item(scale: impl Fn(i32) -> i32) -> Area {
    Area {
        left: scale(BAR_ITEM_LEFT),
        top: scale(BAR_ITEM_INSET),
        right: scale(BAR_ITEM_LEFT + BAR_ITEM_WIDTH),
        bottom: scale(BAR_HEIGHT - BAR_ITEM_INSET),
    }
}

/// Top edge of every row plus the bottom edge of the last, so row `i` spans
/// `tops[i]..tops[i + 1]`. The drop-down is `tops.last() + padding` tall.
pub fn row_tops(entries: &[Entry], scale: impl Fn(i32) -> i32) -> Vec<i32> {
    let mut tops = Vec::with_capacity(entries.len() + 1);
    let mut top = scale(POPUP_PADDING);
    tops.push(top);
    for entry in entries {
        top += scale(entry.height());
        tops.push(top);
    }
    tops
}

/// Total height of a drop-down whose rows are described by `tops`.
pub fn popup_height(tops: &[i32], scale: impl Fn(i32) -> i32) -> i32 {
    tops.last().copied().unwrap_or(0) + scale(POPUP_PADDING)
}

/// The row that contains vertical position `y`, if any.
pub fn row_at(tops: &[i32], y: i32) -> Option<usize> {
    (0..tops.len().saturating_sub(1)).find(|&i| tops[i] <= y && y < tops[i + 1])
}

/// The selectable row after (or before) `current`, wrapping around and
/// skipping headings and separators. With nothing selected, forward gives the
/// first row and backward the last.
pub fn step(entries: &[Entry], current: Option<usize>, forward: bool) -> Option<usize> {
    let count = entries.len();
    if count == 0 {
        return None;
    }
    let start = match (current, forward) {
        (Some(current), _) => current,
        (None, true) => count - 1,
        (None, false) => 0,
    };
    (1..=count)
        .map(|k| {
            if forward {
                (start + k) % count
            } else {
                (start + count - k) % count
            }
        })
        .find(|&i| entries[i].is_selectable())
}

/// Where the top-left corner of a `width` by `height` drop-down goes: at
/// `anchor`, moved only as far as needed to stay inside `work`.
pub fn popup_origin(anchor: (i32, i32), width: i32, height: i32, work: Area) -> (i32, i32) {
    (
        anchor.0.min(work.right - width).max(work.left),
        anchor.1.min(work.bottom - height).max(work.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{RefreshInterval, RunAs, TemperatureUnit, Theme};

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
        assert_eq!(
            checked_labels(&Settings::default()),
            [
                "Every second",
                "Celsius (\u{b0}C)",
                "Match Windows",
                "Administrator"
            ]
        );
        let changed = Settings {
            refresh: RefreshInterval::FiveSeconds,
            unit: TemperatureUnit::Fahrenheit,
            theme: Theme::Dark,
            run_as: RunAs::StandardUser,
        };
        assert_eq!(
            checked_labels(&changed),
            [
                "Every 5 seconds",
                "Fahrenheit (\u{b0}F)",
                "Dark",
                "Standard user"
            ]
        );
    }

    /// Choosing a row's ID applies exactly that choice: afterwards the same row
    /// is the checked one in its group.
    #[test]
    fn every_entry_id_maps_to_the_setting_it_shows() {
        let current = Settings::default();
        for entry in settings_entries(&current) {
            let Some(id) = entry.id() else { continue };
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
    fn commands_change_one_setting_and_reset_restores_the_defaults() {
        let current = Settings {
            refresh: RefreshInterval::TwoSeconds,
            unit: TemperatureUnit::Fahrenheit,
            theme: Theme::Light,
            run_as: RunAs::Administrator,
        };
        let dark = settings_for_command(current, ID_THEME + 2).unwrap();
        assert_eq!(dark.theme, Theme::Dark);
        assert_eq!(dark.refresh, current.refresh);
        assert_eq!(dark.unit, current.unit);
        assert_eq!(dark.run_as, current.run_as);
        let standard = settings_for_command(current, ID_RUN_AS + 1).unwrap();
        assert_eq!(standard.run_as, RunAs::StandardUser);
        assert_eq!(standard.theme, current.theme);
        assert_eq!(
            settings_for_command(current, ID_RESET),
            Some(Settings::default())
        );
    }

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
    fn the_bar_item_scales_and_sits_inside_the_bar() {
        let item = bar_item(identity);
        assert!(item.left > 0 && item.right > item.left);
        assert!(item.top > 0 && item.bottom < BAR_HEIGHT);
        let double = bar_item(|value| value * 2);
        assert_eq!(double.right, item.right * 2);
    }
}
