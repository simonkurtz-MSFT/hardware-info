//! Display decisions for the window, kept free of any drawing code.

use crate::settings::TemperatureUnit;

/// A rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    /// Whether the point lies inside, counting the left and top edges but not
    /// the right and bottom ones, as Windows does.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }
}

/// Where the top-left corner of a `width` by `height` window goes so that it is
/// centered on `screen`, moved only as far as needed to stay inside `work` (the
/// screen minus the taskbar) so it never opens underneath it. A window larger
/// than `work` keeps its top-left corner visible.
pub fn centered_origin(screen: Area, work: Area, width: i32, height: i32) -> (i32, i32) {
    let x = screen.left + (screen.right - screen.left - width) / 2;
    let y = screen.top + (screen.bottom - screen.top - height) / 2;
    (
        x.min(work.right - width).max(work.left),
        y.min(work.bottom - height).max(work.top),
    )
}

/// Formats a Celsius reading in the chosen unit, or `n/a` when there is none.
pub fn format_temperature(celsius: Option<f64>, unit: TemperatureUnit) -> String {
    match celsius {
        Some(value) => format!("{:.1} {}", unit.convert_celsius(value), unit.symbol()),
        None => "n/a".to_string(),
    }
}

/// How hot a temperature is, for color coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Cool,
    Warm,
    Hot,
}

const WARM_FROM_C: f64 = 60.0;
const HOT_FROM_C: f64 = 80.0;
/// A full bar represents this temperature.
const BAR_FULL_C: f64 = 100.0;

pub fn heat(celsius: f64) -> Heat {
    if celsius >= HOT_FROM_C {
        Heat::Hot
    } else if celsius >= WARM_FROM_C {
        Heat::Warm
    } else {
        Heat::Cool
    }
}

/// Fraction of the bar to fill, from 0.0 to 1.0.
pub fn bar_fraction(celsius: f64) -> f64 {
    (celsius / BAR_FULL_C).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_on_the_screen_not_on_the_area_above_the_taskbar() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1920,
        };
        let work = Area {
            bottom: 1848,
            ..screen
        };
        // Equal gaps above and below on the screen; the window ends above the
        // taskbar, so nothing needs to move.
        assert_eq!(centered_origin(screen, work, 828, 1663), (1026, 128));
    }

    #[test]
    fn stays_clear_of_the_taskbar_when_centering_would_overlap_it() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let taskbar_below = Area {
            bottom: 1040,
            ..screen
        };
        // Centered, and it ends exactly at the taskbar, so nothing moves.
        assert_eq!(centered_origin(screen, taskbar_below, 800, 1000), (560, 40));
        // Centered would be y = 25 and end at 1055, under the taskbar: moved up.
        assert_eq!(centered_origin(screen, taskbar_below, 800, 1030), (560, 10));

        let taskbar_above = Area { top: 40, ..screen };
        // Centered would start at y = 25, under a taskbar along the top: moved down.
        assert_eq!(centered_origin(screen, taskbar_above, 800, 1030), (560, 40));
    }

    #[test]
    fn an_area_contains_its_left_and_top_edges_but_not_the_right_and_bottom() {
        let area = Area {
            left: 10,
            top: 20,
            right: 30,
            bottom: 40,
        };
        assert!(area.contains(10, 20));
        assert!(area.contains(29, 39));
        assert!(!area.contains(30, 39));
        assert!(!area.contains(29, 40));
        assert!(!area.contains(9, 25));
    }

    #[test]
    fn a_window_larger_than_the_work_area_keeps_its_corner_visible() {
        let screen = Area {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 800,
        };
        assert_eq!(centered_origin(screen, screen, 1200, 900), (0, 0));
    }

    #[test]
    fn formats_temperatures_in_the_chosen_unit_and_missing_readings() {
        assert_eq!(
            format_temperature(Some(54.7), TemperatureUnit::Celsius),
            "54.7 \u{b0}C"
        );
        assert_eq!(
            format_temperature(Some(54.7), TemperatureUnit::Fahrenheit),
            "130.5 \u{b0}F"
        );
        assert_eq!(format_temperature(None, TemperatureUnit::Celsius), "n/a");
        assert_eq!(format_temperature(None, TemperatureUnit::Fahrenheit), "n/a");
    }

    #[test]
    fn heat_changes_exactly_at_the_thresholds() {
        assert_eq!(heat(59.9), Heat::Cool);
        assert_eq!(heat(WARM_FROM_C), Heat::Warm);
        assert_eq!(heat(79.9), Heat::Warm);
        assert_eq!(heat(HOT_FROM_C), Heat::Hot);
    }

    #[test]
    fn bar_fraction_is_clamped() {
        assert_eq!(bar_fraction(-5.0), 0.0);
        assert_eq!(bar_fraction(50.0), 0.5);
        assert_eq!(bar_fraction(250.0), 1.0);
    }
}
