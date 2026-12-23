//! Coordinates sensor reads into one [`Snapshot`].
//!
//! `Sampler` keeps open handles between passes and separates the initial
//! standard reads from slower elevated-only fallbacks. The standard pass does
//! not access Surface Serial Hub.

use crate::fan::AcpiFans;
use crate::live::{ProcessorClock, memory_use};
use crate::model::{Snapshot, Temperature};
use crate::surface_fan::SurfaceFans;
use crate::temperature::{ThermalZones, build_temperatures};

/// Owns the open sensor handles. Create it once and call [`Sampler::sample`]
/// repeatedly; opening handles is far more expensive than reading them.
pub struct Sampler {
    zones: Result<ThermalZones, String>,
    fans: AcpiFans,
    surface: Option<SurfaceFans>,
    clock: Option<ProcessorClock>,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            zones: ThermalZones::open(),
            fans: AcpiFans::open(),
            surface: None,
            clock: ProcessorClock::open(),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        with_fan_fallback(self.sample_standard(), &mut |snapshot| {
            self.surface
                .get_or_insert_with(SurfaceFans::open)
                .read(snapshot);
        })
    }

    /// Reads standard sources without querying the Surface Serial Hub.
    pub fn sample_standard(&mut self) -> Snapshot {
        let mut snapshot = Snapshot::default();

        match sample_temperatures(self.zones.as_mut(), ThermalZones::read) {
            Ok(temperatures) => snapshot.temperatures = temperatures,
            Err(message) => snapshot.warnings.push(message),
        }

        snapshot.fans = self.fans.read();
        snapshot.cpu_mhz = self.clock.as_mut().and_then(ProcessorClock::read);
        snapshot.memory = memory_use();
        #[cfg(windows)]
        {
            let battery = crate::battery::read();
            snapshot.batteries = battery.batteries;
            snapshot.battery_availability = battery.availability;
            snapshot.power_source = battery.power_source;
            snapshot.charger_watts = battery.charger_watts;
        }
        snapshot
    }
}

fn with_fan_fallback(mut snapshot: Snapshot, read: &mut dyn FnMut(&mut Snapshot)) -> Snapshot {
    if !snapshot.has_fan_speed() {
        read(&mut snapshot);
    }
    snapshot
}

fn sample_temperatures<T>(
    zones: Result<&mut T, &mut String>,
    read: impl FnOnce(&mut T) -> Result<Vec<(String, f64)>, String>,
) -> Result<Vec<Temperature>, String> {
    read(zones.map_err(|message| message.clone())?).map(build_temperatures)
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "tests/sampler.rs"]
mod tests;
