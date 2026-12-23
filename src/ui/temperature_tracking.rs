//! Session-only low/high history for valid temperature and fan readings.

use hardware_info::model::{Fan, Snapshot};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Extrema<T> {
    pub(crate) low: T,
    pub(crate) high: T,
}

impl<T: Copy + PartialOrd> Extrema<T> {
    fn new(value: T) -> Self {
        Self {
            low: value,
            high: value,
        }
    }

    fn include(&mut self, value: T) {
        if value < self.low {
            self.low = value;
        }
        if value > self.high {
            self.high = value;
        }
    }
}

/// Readings are held only while this window process is running. Disabling
/// tracking clears them; enabling starts a fresh range on the next sample.
#[derive(Debug, Default)]
pub(crate) struct TemperatureTracking {
    enabled: bool,
    temperatures: Vec<(String, Extrema<f64>)>,
    fans: Vec<(String, usize, Extrema<u32>)>,
}

impl TemperatureTracking {
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.clear();
            self.enabled = enabled;
        }
    }

    pub(crate) fn reset(&mut self) {
        self.clear();
        self.enabled = false;
    }

    pub(crate) fn observe(&mut self, snapshot: &Snapshot) -> bool {
        if !self.enabled {
            return false;
        }

        let mut changed = false;
        for temperature in &snapshot.temperatures {
            let Some(value) = temperature.celsius.filter(|value| value.is_finite()) else {
                continue;
            };
            let key = if temperature.id.is_empty() {
                temperature.label.clone()
            } else {
                temperature.id.clone()
            };
            changed |= include_temperature(&mut self.temperatures, key, value);
        }

        for (index, fan) in snapshot.fans.iter().enumerate() {
            let occurrence = fan_occurrence(&snapshot.fans, index);
            if let Some(value) = fan.rpm {
                changed |= include_fan(&mut self.fans, &fan.label, occurrence, value);
            }
        }
        changed
    }

    pub(crate) fn temperature_range(&self, id: &str, label: &str) -> Option<Extrema<f64>> {
        let key = if id.is_empty() { label } else { id };
        self.temperatures
            .iter()
            .find(|(saved, _)| saved == key)
            .map(|(_, range)| *range)
    }

    pub(crate) fn fan_range(&self, label: &str, occurrence: usize) -> Option<Extrema<u32>> {
        self.fans
            .iter()
            .find(|(saved_label, saved_occurrence, _)| {
                saved_label == label && *saved_occurrence == occurrence
            })
            .map(|(_, _, range)| *range)
    }

    fn clear(&mut self) {
        self.temperatures.clear();
        self.fans.clear();
    }
}

fn include_temperature(ranges: &mut Vec<(String, Extrema<f64>)>, key: String, value: f64) -> bool {
    for (saved, range) in ranges.iter_mut() {
        if saved == &key {
            let previous = *range;
            range.include(value);
            return *range != previous;
        }
    }
    ranges.push((key, Extrema::new(value)));
    true
}

fn include_fan(
    ranges: &mut Vec<(String, usize, Extrema<u32>)>,
    label: &str,
    occurrence: usize,
    value: u32,
) -> bool {
    for (saved_label, saved_occurrence, range) in ranges.iter_mut() {
        if saved_label == label && *saved_occurrence == occurrence {
            let previous = *range;
            range.include(value);
            return *range != previous;
        }
    }
    ranges.push((label.to_owned(), occurrence, Extrema::new(value)));
    true
}

pub(crate) fn fan_occurrence(fans: &[Fan], index: usize) -> usize {
    fans[..index]
        .iter()
        .filter(|fan| fans[index].label == fan.label)
        .count()
}

#[cfg(test)]
#[path = "tests/temperature_tracking.rs"]
mod tests;
