//! The Settings menu as data and geometry, kept free of any drawing or window
//! code so its behavior can be unit tested.

use crate::settings::{MinimizeTo, RefreshInterval, RunAs, Settings, TemperatureUnit, Theme};
use crate::view::Area;

/// Menu command IDs: each group is a contiguous run, one ID per choice in the
/// order of the settings' `ALL`.
const ID_REFRESH: u32 = 1100;
const ID_UNIT: u32 = 1200;
const ID_THEME: u32 = 1300;
const ID_RUN_AS: u32 = 1400;
const ID_MINIMIZE: u32 = 1500;
pub const ID_RESET: u32 = 1900;
pub const ID_AUTHOR_WEBSITE: u32 = 2000;
pub const AUTHOR_WEBSITE_URL: &str = "https://www.simondoescloud.com";

/// Height of the menu bar across the top of the window, in 96-DPI pixels.
pub const BAR_HEIGHT: i32 = 36;
const BAR_ITEM_LEFT: i32 = 12;
const BAR_ITEM_GAP: i32 = 4;
const BAR_ITEM_INSET: i32 = 4;
const POPUP_PADDING: i32 = 6;
/// The least a drop-down is squeezed to on a small screen, in percent.
const MIN_FIT_PERCENT: i32 = 70;

/// One of the menus in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarMenu {
    Settings,
    About,
}

impl BarMenu {
    /// Left to right, as drawn in the bar.
    pub const ALL: [Self; 2] = [Self::Settings, Self::About];

    /// The text of the bar item.
    pub fn title(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::About => "About",
        }
    }

    /// Width of the bar item, in 96-DPI pixels.
    fn item_width(self) -> i32 {
        match self {
            Self::Settings => 84,
            Self::About => 68,
        }
    }

    /// Width of the drop-down, in 96-DPI pixels.
    pub fn popup_width(self) -> i32 {
        match self {
            Self::Settings => 248,
            Self::About => 392,
        }
    }

    /// The drop-down's rows for `settings`.
    pub fn entries(self, settings: &Settings) -> Vec<Entry> {
        match self {
            Self::Settings => settings_entries(settings),
            Self::About => about_entries(),
        }
    }
}

/// One row of the drop-down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// The name of the program, larger than other text.
    Title(&'static str),
    /// A plain line of text that cannot be chosen.
    Text(&'static str),
    /// Names the group of choices or facts below it.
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
            Self::Title(_) | Self::Text(_) | Self::Heading(_) | Self::Separator => None,
        }
    }

    pub fn is_selectable(&self) -> bool {
        self.id().is_some()
    }

    /// Row height in 96-DPI pixels.
    fn height(&self) -> i32 {
        match self {
            Self::Title(_) => 40,
            Self::Text(_) => 26,
            Self::Heading(_) => 30,
            Self::Separator => 11,
            Self::Choice { .. } | Self::Command { .. } => 34,
        }
    }
}

/// The About drop-down: what the program is, who wrote it and where its source
/// is. Build facts come from the package manifest. Only the author's fixed
/// website is selectable; the repository stays plain text.
pub fn about_entries() -> Vec<Entry> {
    vec![
        Entry::Title("Hardware Info"),
        Entry::Text(concat!("Version ", env!("CARGO_PKG_VERSION"))),
        Entry::Separator,
        Entry::Heading("Developer"),
        Entry::Text(env!("CARGO_PKG_AUTHORS")),
        Entry::Heading("Author's website (opens browser)"),
        Entry::Command {
            id: ID_AUTHOR_WEBSITE,
            label: AUTHOR_WEBSITE_URL,
        },
        Entry::Heading("Source code"),
        Entry::Text(env!("CARGO_PKG_REPOSITORY")),
        Entry::Heading("License"),
        Entry::Text(concat!(env!("CARGO_PKG_LICENSE"), " License")),
        Entry::Separator,
        Entry::Heading("Privacy"),
        Entry::Text("Hardware readings stay on this computer."),
        Entry::Text("Only selecting the website opens a browser."),
    ]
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
    entries.push(Entry::Heading("Minimize to"));
    entries.extend(
        MinimizeTo::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| Entry::Choice {
                id: ID_MINIMIZE + i as u32,
                label: v.menu_label(),
                checked: *v == settings.minimize_to,
            }),
    );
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
    if let Some(i) = index(ID_MINIMIZE, MinimizeTo::ALL.len()) {
        return Some(Settings {
            minimize_to: MinimizeTo::ALL[i],
            ..current
        });
    }
    None
}

/// The clickable item of `menu` in the bar, in client pixels. Items sit left
/// to right in [`BarMenu::ALL`] order.
pub fn bar_item(menu: BarMenu, scale: impl Fn(i32) -> i32) -> Area {
    let left: i32 = BarMenu::ALL
        .iter()
        .take_while(|&&other| other != menu)
        .map(|other| other.item_width() + BAR_ITEM_GAP)
        .sum::<i32>()
        + BAR_ITEM_LEFT;
    Area {
        left: scale(left),
        top: scale(BAR_ITEM_INSET),
        right: scale(left + menu.item_width()),
        bottom: scale(BAR_HEIGHT - BAR_ITEM_INSET),
    }
}

/// The bar item at a client position, if any.
pub fn bar_menu_at(x: i32, y: i32, scale: impl Fn(i32) -> i32 + Copy) -> Option<BarMenu> {
    BarMenu::ALL
        .into_iter()
        .find(|&menu| bar_item(menu, scale).contains(x, y))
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

/// The share of its natural height, in percent, to draw a drop-down at so that
/// it fits a work area `work_height` tall. Rows are squeezed at most to
/// [`MIN_FIT_PERCENT`] so that text stays readable; beyond that the drop-down
/// is simply kept as high on the screen as it can be.
pub fn fit_percent(height: i32, work_height: i32) -> i32 {
    if height <= 0 || work_height <= 0 || height <= work_height {
        return 100;
    }
    (work_height * 100 / height).clamp(MIN_FIT_PERCENT, 100)
}

/// Where the top-left corner of a `width` by `height` drop-down goes: at
/// `anchor`, moved only as far as needed to stay inside `work`.
pub fn popup_origin(anchor: (i32, i32), width: i32, height: i32, work: Area) -> (i32, i32) {
    (
        anchor.0.min(work.right - width).max(work.left),
        anchor.1.min(work.bottom - height).max(work.top),
    )
}

/// When clamping would cover the bar items, flip above them or move beside
/// them so both items remain reachable even with a tall Settings menu.
pub fn clear_bar(origin: (i32, i32), width: i32, height: i32, bar: Area, work: Area) -> (i32, i32) {
    let (x, y) = origin;
    if y >= bar.bottom || y + height <= bar.top || x >= bar.right || x + width <= bar.left {
        return origin;
    }
    if bar.top - height >= work.top {
        (x, bar.top - height)
    } else if bar.right + width <= work.right {
        (bar.right, y)
    } else if bar.left - width >= work.left {
        (bar.left - width, y)
    } else {
        origin
    }
}

#[cfg(test)]
mod tests {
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
                x >= work.left
                    && x + 280 <= work.right
                    && y >= work.top
                    && y + height <= work.bottom
            );
            assert!(y >= bar.bottom || y + height <= bar.top || x + 280 <= bar.left);
        }
    }

    use super::*;
    use crate::settings::{MinimizeTo, RefreshInterval, RunAs, TemperatureUnit, Theme};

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
                "Administrator",
                "Taskbar"
            ]
        );
        let changed = Settings {
            refresh: RefreshInterval::FiveSeconds,
            unit: TemperatureUnit::Fahrenheit,
            theme: Theme::Dark,
            run_as: RunAs::StandardUser,
            minimize_to: MinimizeTo::SystemTray,
        };
        assert_eq!(
            checked_labels(&changed),
            [
                "Every 5 seconds",
                "Fahrenheit (\u{b0}F)",
                "Dark",
                "Standard user",
                "System tray"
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
            minimize_to: MinimizeTo::Taskbar,
        };
        let dark = settings_for_command(current, ID_THEME + 2).unwrap();
        assert_eq!(dark.theme, Theme::Dark);
        assert_eq!(dark.refresh, current.refresh);
        assert_eq!(dark.unit, current.unit);
        assert_eq!(dark.run_as, current.run_as);
        assert_eq!(dark.minimize_to, current.minimize_to);
        let standard = settings_for_command(current, ID_RUN_AS + 1).unwrap();
        assert_eq!(standard.run_as, RunAs::StandardUser);
        assert_eq!(standard.theme, current.theme);
        let tray = settings_for_command(current, ID_MINIMIZE + 1).unwrap();
        assert_eq!(tray.minimize_to, MinimizeTo::SystemTray);
        assert_eq!(tray.run_as, current.run_as);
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

    fn texts(entries: &[Entry]) -> Vec<&'static str> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Title(text) | Entry::Text(text) | Entry::Heading(text) => Some(*text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn about_states_version_developer_repository_and_license_from_the_manifest() {
        let entries = about_entries();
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
        assert!(texts.contains(&"Hardware readings stay on this computer."));
    }

    #[test]
    fn about_offers_only_the_author_website_for_mouse_and_keyboard_activation() {
        let entries = about_entries();
        let selectable: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.is_selectable())
            .collect();
        assert_eq!(selectable.len(), 1);
        let (index, entry) = selectable[0];
        assert_eq!(
            *entry,
            Entry::Command {
                id: ID_AUTHOR_WEBSITE,
                label: "https://www.simondoescloud.com",
            }
        );
        assert!(matches!(entries[index - 1], Entry::Heading(label) if label.contains("website")));
        assert_eq!(step(&entries, None, true), Some(index));
        assert_eq!(step(&entries, None, false), Some(index));
        let tops = row_tops(&entries, identity);
        assert_eq!(row_at(&tops, tops[index]), Some(index));
        assert_eq!(entries[index].id(), Some(ID_AUTHOR_WEBSITE));
        assert_eq!(
            settings_for_command(Settings::default(), ID_AUTHOR_WEBSITE),
            None
        );
    }

    #[test]
    fn each_bar_menu_opens_its_own_rows_at_its_own_width() {
        let settings = Settings::default();
        assert_eq!(
            BarMenu::Settings.entries(&settings),
            settings_entries(&settings)
        );
        assert_eq!(BarMenu::About.entries(&settings), about_entries());
        assert!(BarMenu::About.popup_width() > BarMenu::Settings.popup_width());
        assert_eq!(BarMenu::About.title(), "About");
    }
}
