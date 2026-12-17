//! The window's display preferences. Pure logic: `settings_store` reads and
//! writes them, and nothing else is ever persisted.

use std::time::Duration;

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

    pub fn duration(self) -> Duration {
        Duration::from_secs(u64::from(self.seconds()))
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

    pub fn from_celsius(self, celsius: f64) -> f64 {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub refresh: RefreshInterval,
    pub unit: TemperatureUnit,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh: RefreshInterval::OneSecond,
            unit: TemperatureUnit::Celsius,
            theme: Theme::System,
        }
    }
}

/// The three numbers a [`Settings`] is stored as: refresh seconds, unit, theme.
pub type Stored = (u32, u32, u32);

impl Settings {
    pub fn to_stored(self) -> Stored {
        (
            self.refresh.seconds(),
            self.unit.stored(),
            self.theme.stored(),
        )
    }

    /// Rebuilds settings from stored numbers. A value that is missing or not
    /// one this version knows falls back to its default on its own, so one bad
    /// value never discards the others.
    pub fn from_stored(refresh: Option<u32>, unit: Option<u32>, theme: Option<u32>) -> Self {
        let default = Self::default();
        Self {
            refresh: refresh
                .and_then(RefreshInterval::from_seconds)
                .unwrap_or(default.refresh),
            unit: unit
                .and_then(TemperatureUnit::from_stored)
                .unwrap_or(default.unit),
            theme: theme.and_then(Theme::from_stored).unwrap_or(default.theme),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_original_behavior() {
        let settings = Settings::default();
        assert_eq!(settings.refresh.duration(), Duration::from_secs(1));
        assert_eq!(settings.unit, TemperatureUnit::Celsius);
        assert_eq!(settings.theme, Theme::System);
    }

    #[test]
    fn every_choice_survives_a_round_trip() {
        for refresh in RefreshInterval::ALL {
            for unit in TemperatureUnit::ALL {
                for theme in Theme::ALL {
                    let settings = Settings {
                        refresh,
                        unit,
                        theme,
                    };
                    let (r, u, t) = settings.to_stored();
                    assert_eq!(Settings::from_stored(Some(r), Some(u), Some(t)), settings);
                }
            }
        }
    }

    #[test]
    fn unknown_or_missing_values_fall_back_one_by_one() {
        let restored = Settings::from_stored(Some(7), Some(1), None);
        assert_eq!(restored.refresh, RefreshInterval::OneSecond);
        assert_eq!(restored.unit, TemperatureUnit::Fahrenheit);
        assert_eq!(restored.theme, Theme::System);
        assert_eq!(
            Settings::from_stored(None, Some(99), Some(99)),
            Settings::default()
        );
    }

    #[test]
    fn fahrenheit_conversion_is_exact_at_known_points() {
        let f = TemperatureUnit::Fahrenheit;
        assert_eq!(f.from_celsius(0.0), 32.0);
        assert_eq!(f.from_celsius(100.0), 212.0);
        assert_eq!(f.from_celsius(-40.0), -40.0);
        assert_eq!(TemperatureUnit::Celsius.from_celsius(54.7), 54.7);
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
