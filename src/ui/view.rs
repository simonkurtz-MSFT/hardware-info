//! Display decisions for the window, kept free of any drawing code.

use crate::settings::TemperatureUnit;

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
