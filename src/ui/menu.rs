//! The Settings menu as data and geometry, kept free of any drawing or window
//! code so its behavior can be unit tested.

use crate::settings::{
    LabelAlignment, MinimizeTo, RefreshInterval, ReleaseCheckMode, RunAs, Settings,
    TemperatureUnit, Theme,
};
use crate::view::Area;

/// Menu command IDs: each group is a contiguous run, one ID per choice in the
/// order of the settings' `ALL`.
const ID_REFRESH: u32 = 1100;
const ID_UNIT: u32 = 1200;
const ID_THEME: u32 = 1300;
const ID_RUN_AS: u32 = 1400;
const ID_MINIMIZE: u32 = 1500;
const ID_RELEASE_CHECK: u32 = 1600;
const ID_SHOW_UNAVAILABLE: u32 = 1700;
const ID_LABEL_ALIGNMENT: u32 = 1800;
pub const ID_TRACK_EXTREMA: u32 = 1810;
pub const ID_RESET: u32 = 1900;
pub const ID_AUTHOR_WEBSITE: u32 = 2000;
pub const ID_CHECK_RELEASE: u32 = 2001;
pub const ID_OPEN_RELEASE: u32 = 2002;
pub const ID_SOURCE_CODE: u32 = 2003;
pub const ID_PRIVACY_POLICY: u32 = 2004;
pub const AUTHOR_WEBSITE_URL: &str = "https://www.simondoescloud.com";
pub const SOURCE_CODE_URL: &str = "https://github.com/simonkurtz-MSFT/hardware-info";
pub const PRIVACY_POLICY_URL: &str = concat!(
    "https://github.com/simonkurtz-MSFT/hardware-info/blob/v",
    env!("CARGO_PKG_VERSION"),
    "/docs/privacy.md"
);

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

    pub fn adjacent(self, forward: bool) -> Self {
        let index = Self::ALL.iter().position(|&menu| menu == self).unwrap();
        let offset = if forward { 1 } else { Self::ALL.len() - 1 };
        Self::ALL[(index + offset) % Self::ALL.len()]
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
    #[cfg(test)]
    pub fn entries(self, settings: &Settings) -> Vec<Entry> {
        self.entries_with_tracking(settings, false)
    }

    pub fn entries_with_tracking(self, settings: &Settings, tracking_enabled: bool) -> Vec<Entry> {
        match self {
            Self::Settings => settings_entries_with_tracking(settings, tracking_enabled),
            Self::About => about_entries(settings.release_check),
        }
    }
}

/// One row of the drop-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// The name of the program, larger than other text.
    Title(&'static str),
    /// A plain line of text that cannot be chosen.
    Text(&'static str),
    /// A plain line of text built for the current window state.
    TextOwned(String),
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
    /// A selectable, colored link with text derived from the current state.
    Link {
        id: u32,
        label: String,
    },
}

impl Entry {
    pub fn id(&self) -> Option<u32> {
        match self {
            Self::Choice { id, .. } | Self::Command { id, .. } | Self::Link { id, .. } => Some(*id),
            Self::Title(_)
            | Self::Text(_)
            | Self::TextOwned(_)
            | Self::Heading(_)
            | Self::Separator => None,
        }
    }

    pub fn is_selectable(&self) -> bool {
        self.id().is_some()
    }

    /// Row height in 96-DPI pixels.
    fn height(&self) -> i32 {
        match self {
            Self::Title(_) => 40,
            Self::Text(_) | Self::TextOwned(_) => 26,
            Self::Heading(_) => 30,
            Self::Separator => 11,
            Self::Choice { .. } | Self::Command { .. } | Self::Link { .. } => 34,
        }
    }
}

/// The About drop-down: what the program is, who wrote it and where its source
/// is. Build facts come from the package manifest. External links are fixed
/// destinations, and the privacy policy prefers the packaged local document.
pub fn about_entries(release_check: ReleaseCheckMode) -> Vec<Entry> {
    let mut entries = vec![
        Entry::Title("Hardware Info"),
        Entry::Text(concat!("Version ", env!("CARGO_PKG_VERSION"))),
        Entry::Separator,
        Entry::Heading("Releases"),
    ];
    if release_check.is_enabled() {
        entries.push(Entry::Command {
            id: ID_CHECK_RELEASE,
            label: "Check for a newer release",
        });
        entries.push(Entry::Text(
            "Startup checks use the selected release channel.",
        ));
    } else {
        entries.push(Entry::Text(
            "Select Release or Pre-release in Settings to check.",
        ));
    }
    entries.extend([
        Entry::Separator,
        Entry::Heading("Developer"),
        Entry::Text(env!("CARGO_PKG_AUTHORS")),
        Entry::Heading("Author's website (opens browser)"),
        Entry::Command {
            id: ID_AUTHOR_WEBSITE,
            label: AUTHOR_WEBSITE_URL,
        },
        Entry::Heading("Source code"),
        Entry::Command {
            id: ID_SOURCE_CODE,
            label: env!("CARGO_PKG_REPOSITORY"),
        },
        Entry::Heading("License"),
        Entry::Text(concat!(env!("CARGO_PKG_LICENSE"), " License")),
        Entry::Separator,
        Entry::Heading("Privacy"),
        Entry::Text("Hardware readings stay on this computer."),
        Entry::Text("The policy opens only when selected."),
    ]);
    entries.push(Entry::Command {
        id: ID_PRIVACY_POLICY,
        label: "Privacy policy",
    });
    entries
}

pub fn about_entries_with_status(
    status: &crate::release_check::ReleaseStatus,
    last_checked: Option<&str>,
    release_check: ReleaseCheckMode,
) -> Vec<Entry> {
    let mut entries = about_entries(release_check);
    if !release_check.is_enabled() {
        return entries;
    }
    let status_entries = match status {
        crate::release_check::ReleaseStatus::NeverChecked => vec![Entry::TextOwned(
            "Release status: not checked yet.".to_string(),
        )],
        crate::release_check::ReleaseStatus::Checking => {
            vec![Entry::TextOwned("Release status: checking...".to_string())]
        }
        crate::release_check::ReleaseStatus::UpToDate => {
            vec![Entry::TextOwned("Release status: up to date.".to_string())]
        }
        crate::release_check::ReleaseStatus::Failed(error) => {
            vec![
                Entry::TextOwned(format!("Release status: {error}")),
                Entry::Text("GitHub request metadata may be visible."),
            ]
        }
        crate::release_check::ReleaseStatus::Newer { tag, .. } => {
            vec![Entry::Link {
                id: ID_OPEN_RELEASE,
                label: format!("Version {tag} is available"),
            }]
        }
    };
    let mut status_entries = status_entries;
    if !matches!(
        status,
        crate::release_check::ReleaseStatus::Failed(_)
            | crate::release_check::ReleaseStatus::Newer { .. }
    ) {
        if let Some(checked) = last_checked {
            status_entries.push(Entry::TextOwned(format!("Last checked: {checked}")));
        }
        status_entries.push(Entry::Text("GitHub request metadata may be visible."));
    }
    let releases_end = entries
        .iter()
        .position(|entry| matches!(entry, Entry::Heading("Releases")))
        .and_then(|releases| {
            entries
                .iter()
                .enumerate()
                .skip(releases + 1)
                .find_map(|(index, entry)| matches!(entry, Entry::Separator).then_some(index))
        })
        .unwrap_or(entries.len());
    entries.splice(releases_end..releases_end, status_entries);
    entries
}

/// The drop-down for `settings`: each group of choices under its heading, with
/// the current choice checked, then "Reset to defaults".
#[cfg(test)]
pub fn settings_entries(settings: &Settings) -> Vec<Entry> {
    settings_entries_with_tracking(settings, false)
}

pub fn settings_entries_with_tracking(settings: &Settings, tracking_enabled: bool) -> Vec<Entry> {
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
    if RunAs::ALL.len() > 1 {
        entries.push(Entry::Heading("Run as (restart now)"));
        entries.extend(RunAs::ALL.iter().enumerate().map(|(i, v)| Entry::Choice {
            id: ID_RUN_AS + i as u32,
            label: v.menu_label(),
            checked: *v == settings.run_as,
        }));
    }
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
    entries.push(Entry::Choice {
        id: ID_SHOW_UNAVAILABLE,
        label: "Show unavailable values",
        checked: settings.show_unavailable,
    });
    entries.push(Entry::Heading("Low/high tracking (this session)"));
    entries.push(Entry::Choice {
        id: ID_TRACK_EXTREMA,
        label: "Track low/high readings",
        checked: tracking_enabled,
    });
    entries.push(Entry::Heading("Label alignment"));
    entries.extend(
        LabelAlignment::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| Entry::Choice {
                id: ID_LABEL_ALIGNMENT + i as u32,
                label: v.menu_label(),
                checked: *v == settings.label_alignment,
            }),
    );
    entries.push(Entry::Heading("Release checks"));
    entries.extend(
        ReleaseCheckMode::ALL
            .iter()
            .enumerate()
            .map(|(i, mode)| Entry::Choice {
                id: ID_RELEASE_CHECK + i as u32,
                label: mode.menu_label(),
                checked: *mode == settings.release_check,
            }),
    );
    entries.push(Entry::Separator);
    entries.push(Entry::Command {
        id: ID_RESET,
        label: "Reset to defaults",
    });
    entries
}

pub fn tracking_for_command(enabled: bool, id: u32) -> Option<bool> {
    (id == ID_TRACK_EXTREMA).then_some(!enabled)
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
    if id == ID_SHOW_UNAVAILABLE {
        return Some(Settings {
            show_unavailable: !current.show_unavailable,
            ..current
        });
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
    if let Some(i) = index(ID_LABEL_ALIGNMENT, LabelAlignment::ALL.len()) {
        return Some(Settings {
            label_alignment: LabelAlignment::ALL[i],
            ..current
        });
    }
    if let Some(i) = index(ID_RELEASE_CHECK, ReleaseCheckMode::ALL.len()) {
        return Some(Settings {
            release_check: ReleaseCheckMode::ALL[i],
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

#[derive(Debug, PartialEq, Eq)]
pub enum PointerTarget {
    Heading(BarMenu),
    Connected,
    Outside,
}

/// Classifies a captured pointer in owner-client coordinates. The strip around
/// the headings joins them to an adjacent popup and bridges their small gaps.
pub fn pointer_target(
    x: i32,
    y: i32,
    popup: Area,
    scale: impl Fn(i32) -> i32 + Copy,
) -> PointerTarget {
    if let Some(menu) = bar_menu_at(x, y, scale) {
        return PointerTarget::Heading(menu);
    }
    let first = bar_item(BarMenu::ALL[0], scale);
    let last = bar_item(BarMenu::ALL[BarMenu::ALL.len() - 1], scale);
    if popup.contains(x, y)
        || (x >= first.left && x < last.right && y >= 0 && y < scale(BAR_HEIGHT))
    {
        PointerTarget::Connected
    } else {
        PointerTarget::Outside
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
#[path = "tests/menu.rs"]
mod tests;
