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
}

/// The unit temperatures are shown in. Readings, color coding and the bars
/// always work in Celsius; only the displayed number changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperatureUnit {
    Celsius,
    Fahrenheit,
}

/// Horizontal alignment for label text in label/value dashboard rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelAlignment {
    Left,
    Right,
}

impl LabelAlignment {
    pub const ALL: [Self; 2] = [Self::Left, Self::Right];

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Left => "Left aligned",
            Self::Right => "Right aligned",
        }
    }

    fn stored(self) -> u32 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }

    fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.stored() == value)
    }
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

/// Which release channel the window may check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseCheckMode {
    Off,
    Release,
    PreRelease,
}

impl ReleaseCheckMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Release, Self::PreRelease];

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Release => "Release",
            Self::PreRelease => "Pre-release",
        }
    }

    pub fn is_enabled(self) -> bool {
        self != Self::Off
    }

    pub(crate) fn stored(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Release => 1,
            Self::PreRelease => 2,
        }
    }

    pub(crate) fn from_stored(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.stored() == value)
    }

    pub(crate) fn from_legacy(
        check_for_updates: Option<u32>,
        include_prereleases: Option<u32>,
    ) -> Self {
        if check_for_updates != Some(1) {
            Self::Off
        } else if include_prereleases == Some(1) {
            Self::PreRelease
        } else {
            Self::Release
        }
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
    #[cfg(not(feature = "microsoft-store"))]
    pub const ALL: [Self; 2] = [Self::Administrator, Self::StandardUser];

    #[cfg(feature = "microsoft-store")]
    pub const ALL: [Self; 1] = [Self::StandardUser];

    pub fn from_elevation(elevated: bool) -> Self {
        #[cfg(feature = "microsoft-store")]
        {
            let _ = elevated;
            Self::StandardUser
        }
        #[cfg(not(feature = "microsoft-store"))]
        {
            if elevated {
                Self::Administrator
            } else {
                Self::StandardUser
            }
        }
    }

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

    pub fn is_active(self, elevated: bool) -> bool {
        #[cfg(feature = "microsoft-store")]
        {
            self == Self::StandardUser && !elevated
        }
        #[cfg(not(feature = "microsoft-store"))]
        {
            matches!(
                (self, elevated),
                (Self::Administrator, true) | (Self::StandardUser, false)
            )
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionDecision {
    AlreadyActive,
    StartHandoff,
    PrivilegeUnknown,
    HandoffChild,
}

pub fn transition_decision(
    requested: RunAs,
    elevated: Option<bool>,
    is_handoff_child: bool,
) -> TransitionDecision {
    if is_handoff_child {
        return TransitionDecision::HandoffChild;
    }
    match elevated {
        Some(active) if requested.is_active(active) => TransitionDecision::AlreadyActive,
        Some(_) => TransitionDecision::StartHandoff,
        None => TransitionDecision::PrivilegeUnknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupAction {
    Show,
    ShowWithPrivilegeError,
    StartHiddenHandoff,
    WaitForHiddenCommit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffWindowAction {
    Close,
    Reveal,
    Keep,
}

impl StartupAction {
    pub fn from_transition(transition: TransitionDecision) -> Self {
        match transition {
            TransitionDecision::AlreadyActive => Self::Show,
            TransitionDecision::PrivilegeUnknown => Self::ShowWithPrivilegeError,
            TransitionDecision::StartHandoff => Self::StartHiddenHandoff,
            TransitionDecision::HandoffChild => Self::WaitForHiddenCommit,
        }
    }

    pub fn handoff_finished(&mut self, succeeded: bool) -> HandoffWindowAction {
        let action = if succeeded {
            HandoffWindowAction::Close
        } else if *self == Self::StartHiddenHandoff {
            HandoffWindowAction::Reveal
        } else {
            HandoffWindowAction::Keep
        };
        *self = Self::Show;
        action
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
            Self::SystemTray => "System tray",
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
    pub release_check: ReleaseCheckMode,
    /// Show missing readings and details in muted text instead of omitting them.
    pub show_unavailable: bool,
    pub label_alignment: LabelAlignment,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh: RefreshInterval::OneSecond,
            unit: TemperatureUnit::Celsius,
            theme: Theme::System,
            run_as: if cfg!(feature = "microsoft-store") {
                RunAs::StandardUser
            } else {
                RunAs::Administrator
            },
            minimize_to: MinimizeTo::Taskbar,
            release_check: ReleaseCheckMode::Off,
            show_unavailable: false,
            label_alignment: LabelAlignment::Left,
        }
    }
}

/// Stored settings in order: refresh seconds, unit, theme, run-as, minimize-to,
/// release-check mode, unavailable-value visibility and label alignment.
pub type Stored = [u32; 8];

impl Settings {
    pub fn with_active_mode(mut self, elevated: bool) -> Self {
        self.run_as = RunAs::from_elevation(elevated);
        self
    }

    pub fn to_stored(self) -> Stored {
        [
            self.refresh.seconds(),
            self.unit.stored(),
            self.theme.stored(),
            self.run_as.stored(),
            self.minimize_to.stored(),
            self.release_check.stored(),
            u32::from(self.show_unavailable),
            self.label_alignment.stored(),
        ]
    }

    /// Rebuilds settings from stored numbers. A value that is missing or not
    /// one this version knows falls back to its default on its own, so one bad
    /// value never discards the others.
    pub fn from_stored(values: [Option<u32>; 8]) -> Self {
        let [
            refresh,
            unit,
            theme,
            run_as,
            minimize_to,
            release_check,
            show_unavailable,
            label_alignment,
        ] = values;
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
            release_check: release_check
                .and_then(ReleaseCheckMode::from_stored)
                .unwrap_or(ReleaseCheckMode::Off),
            show_unavailable: show_unavailable == Some(1),
            label_alignment: label_alignment
                .and_then(LabelAlignment::from_stored)
                .unwrap_or(default.label_alignment),
        }
    }
}

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
