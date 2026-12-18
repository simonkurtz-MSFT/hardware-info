//! The window's display preferences. Pure logic: `settings_store` reads and
//! writes them, and nothing else is ever persisted.

/// How often the window re-reads the sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshInterval {
    OneSecond,
    TwoSeconds,
    FiveSeconds,
}

impl RefreshInterval {
    pub const ALL: [Self; 3] = [Self::OneSecond, Self::TwoSeconds, Self::FiveSeconds];

    pub fn seconds(self) -> u32 {
        match self {
            Self::OneSecond => 1,
            Self::TwoSeconds => 2,
            Self::FiveSeconds => 5,
        }
    }

    pub fn from_seconds(seconds: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.seconds() == seconds)
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::OneSecond => "Every second",
            Self::TwoSeconds => "Every 2 seconds",
            Self::FiveSeconds => "Every 5 seconds",
        }
    }

    /// The sentence shown at the bottom of the window.
    pub fn footer_text(self) -> &'static str {
        match self {
            Self::OneSecond => "Refreshes every second.",
            Self::TwoSeconds => "Refreshes every 2 seconds.",
            Self::FiveSeconds => "Refreshes every 5 seconds.",
        }
    }
}

/// The unit temperatures are shown in. Readings, color coding and the bars
/// always work in Celsius; only the displayed number changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperatureUnit {
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    pub const ALL: [Self; 2] = [Self::Celsius, Self::Fahrenheit];

    pub fn convert_celsius(self, celsius: f64) -> f64 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius * 9.0 / 5.0 + 32.0,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "\u{b0}C",
            Self::Fahrenheit => "\u{b0}F",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Celsius => "Celsius (\u{b0}C)",
            Self::Fahrenheit => "Fahrenheit (\u{b0}F)",
        }
    }

    fn stored(self) -> u32 {
        match self {
            Self::Celsius => 0,
            Self::Fahrenheit => 1,
        }
    }

    fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.stored() == value)
    }
}

/// Which colors the window uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// Follow the Windows light/dark setting.
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Whether to draw dark, given what the Windows setting currently says.
    pub fn is_dark(self, system_is_dark: bool) -> bool {
        match self {
            Self::System => system_is_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::System => "Match Windows",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn stored(self) -> u32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.stored() == value)
    }
}

/// Which privileges the window asks for when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAs {
    /// Ask Windows (the UAC prompt) to start the window elevated.
    Administrator,
    /// Run with the privileges the program was started with.
    StandardUser,
}

impl RunAs {
    pub const ALL: [Self; 2] = [Self::Administrator, Self::StandardUser];

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Administrator => "Administrator",
            Self::StandardUser => "Standard user",
        }
    }

    /// Saved as the value of `RunAsAdministrator`: 1 for yes, 0 for no.
    fn stored(self) -> u32 {
        match self {
            Self::Administrator => 1,
            Self::StandardUser => 0,
        }
    }

    fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.stored() == value)
    }

    /// Whether starting with this choice means asking Windows to relaunch the
    /// program elevated. Never when it already is elevated, which is also what
    /// stops the relaunched copy from relaunching again.
    pub fn needs_relaunch(self, elevated: bool) -> bool {
        self == Self::Administrator && !elevated
    }
}

/// Where the window goes when it is minimized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimizeTo {
    /// Stay on the taskbar, as every Windows program does by default.
    Taskbar,
    /// Leave the taskbar and wait as an icon in the notification area, which
    /// brings the window back when clicked.
    SystemTray,
}

impl MinimizeTo {
    pub const ALL: [Self; 2] = [Self::Taskbar, Self::SystemTray];

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Taskbar => "Taskbar",
            Self::SystemTray => "System tray (\u{2c4} by main clock)",
        }
    }

    /// Saved as the value of `MinimizeToTray`: 1 for yes, 0 for no.
    fn stored(self) -> u32 {
        match self {
            Self::Taskbar => 0,
            Self::SystemTray => 1,
        }
    }

    fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.stored() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub refresh: RefreshInterval,
    pub unit: TemperatureUnit,
    pub theme: Theme,
    pub run_as: RunAs,
    pub minimize_to: MinimizeTo,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh: RefreshInterval::OneSecond,
            unit: TemperatureUnit::Celsius,
            theme: Theme::System,
            run_as: RunAs::Administrator,
            minimize_to: MinimizeTo::Taskbar,
        }
    }
}

/// The numbers a [`Settings`] is stored as: refresh seconds, unit, theme,
/// run-as choice and minimize-to choice.
pub type Stored = (u32, u32, u32, u32, u32);

impl Settings {
    pub fn to_stored(self) -> Stored {
        (
            self.refresh.seconds(),
            self.unit.stored(),
            self.theme.stored(),
            self.run_as.stored(),
            self.minimize_to.stored(),
        )
    }

    /// Rebuilds settings from stored numbers. A value that is missing or not
    /// one this version knows falls back to its default on its own, so one bad
    /// value never discards the others.
    pub fn from_stored(
        refresh: Option<u32>,
        unit: Option<u32>,
        theme: Option<u32>,
        run_as: Option<u32>,
        minimize_to: Option<u32>,
    ) -> Self {
        let default = Self::default();
        Self {
            refresh: refresh
                .and_then(RefreshInterval::from_seconds)
                .unwrap_or(default.refresh),
            unit: unit
                .and_then(TemperatureUnit::from_stored)
                .unwrap_or(default.unit),
            theme: theme.and_then(Theme::from_stored).unwrap_or(default.theme),
            run_as: run_as
                .and_then(RunAs::from_stored)
                .unwrap_or(default.run_as),
            minimize_to: minimize_to
                .and_then(MinimizeTo::from_stored)
                .unwrap_or(default.minimize_to),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_original_behavior() {
        let settings = Settings::default();
        assert_eq!(settings.refresh.seconds(), 1);
        assert_eq!(settings.unit, TemperatureUnit::Celsius);
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.run_as, RunAs::Administrator);
        assert_eq!(settings.minimize_to, MinimizeTo::Taskbar);
    }

    #[test]
    fn every_choice_survives_a_round_trip() {
        for refresh in RefreshInterval::ALL {
            for unit in TemperatureUnit::ALL {
                for theme in Theme::ALL {
                    for run_as in RunAs::ALL {
                        for minimize_to in MinimizeTo::ALL {
                            let settings = Settings {
                                refresh,
                                unit,
                                theme,
                                run_as,
                                minimize_to,
                            };
                            let (r, u, t, a, m) = settings.to_stored();
                            assert_eq!(
                                Settings::from_stored(Some(r), Some(u), Some(t), Some(a), Some(m)),
                                settings
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn unknown_or_missing_values_fall_back_one_by_one() {
        let restored = Settings::from_stored(Some(7), Some(1), None, Some(0), Some(1));
        assert_eq!(restored.refresh, RefreshInterval::OneSecond);
        assert_eq!(restored.unit, TemperatureUnit::Fahrenheit);
        assert_eq!(restored.theme, Theme::System);
        assert_eq!(restored.run_as, RunAs::StandardUser);
        assert_eq!(restored.minimize_to, MinimizeTo::SystemTray);
        assert_eq!(
            Settings::from_stored(None, Some(99), Some(99), Some(99), Some(99)),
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
            .to_stored()
            .3
        };
        assert_eq!(saved(RunAs::Administrator), 1);
        assert_eq!(saved(RunAs::StandardUser), 0);
    }

    #[test]
    fn minimize_to_is_saved_as_a_yes_or_no_value() {
        let saved = |minimize_to| {
            Settings {
                minimize_to,
                ..Settings::default()
            }
            .to_stored()
            .4
        };
        assert_eq!(saved(MinimizeTo::SystemTray), 1);
        assert_eq!(saved(MinimizeTo::Taskbar), 0);
    }

    #[test]
    fn settings_saved_before_run_as_existed_ask_for_administrator() {
        let restored = Settings::from_stored(Some(2), Some(0), Some(1), None, None);
        assert_eq!(restored.run_as, RunAs::Administrator);
        assert_eq!(restored.refresh, RefreshInterval::TwoSeconds);
    }

    #[test]
    fn settings_saved_before_the_tray_existed_stay_on_the_taskbar() {
        let restored = Settings::from_stored(Some(2), Some(0), Some(1), Some(0), None);
        assert_eq!(restored.minimize_to, MinimizeTo::Taskbar);
        assert_eq!(restored.run_as, RunAs::StandardUser);
    }

    #[test]
    fn relaunches_only_to_gain_administrator_rights_it_does_not_have() {
        assert!(RunAs::Administrator.needs_relaunch(false));
        // Already elevated, including the relaunched copy: never again.
        assert!(!RunAs::Administrator.needs_relaunch(true));
        assert!(!RunAs::StandardUser.needs_relaunch(false));
        assert!(!RunAs::StandardUser.needs_relaunch(true));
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

    #[test]
    fn footer_names_the_chosen_interval() {
        assert_eq!(
            RefreshInterval::OneSecond.footer_text(),
            "Refreshes every second."
        );
        assert_eq!(
            RefreshInterval::FiveSeconds.footer_text(),
            "Refreshes every 5 seconds."
        );
    }
}
