//! Coordinates sensor reads into one [`Snapshot`].
//!
//! `Sampler` keeps open handles between passes and separates the initial
//! standard reads from slower elevated-only fallbacks. The standard pass does
//! not access Surface Serial Hub.

use crate::fan::AcpiFans;
use crate::live::{ProcessorClock, memory_use};
use crate::model::Snapshot;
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
        let mut snapshot = self.sample_standard();
        if !snapshot.has_fan_speed() {
            self.surface
                .get_or_insert_with(SurfaceFans::open)
                .read(&mut snapshot);
        }
        snapshot
    }

    /// Reads standard sources without querying the Surface Serial Hub.
    pub fn sample_standard(&mut self) -> Snapshot {
        let mut snapshot = Snapshot::default();

        match &mut self.zones {
            Ok(zones) => match zones.read() {
                Ok(raw) => snapshot.temperatures = build_temperatures(raw),
                Err(message) => snapshot.warnings.push(message),
            },
            Err(message) => snapshot.warnings.push(message.clone()),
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

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}
