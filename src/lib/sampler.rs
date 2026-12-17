//! One sampling pass over every sensor source.

use crate::fan::AcpiFans;
use crate::model::Snapshot;
use crate::temperature::{ThermalZones, build_temperatures};

/// Owns the open sensor handles. Create it once and call [`Sampler::sample`]
/// repeatedly; opening handles is far more expensive than reading them.
pub struct Sampler {
    zones: Result<ThermalZones, String>,
    fans: AcpiFans,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            zones: ThermalZones::open(),
            fans: AcpiFans::open(),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        let mut snapshot = Snapshot::default();

        match &mut self.zones {
            Ok(zones) => match zones.read() {
                Ok(raw) => snapshot.temperatures = build_temperatures(raw),
                Err(message) => snapshot.warnings.push(message),
            },
            Err(message) => snapshot.warnings.push(message.clone()),
        }

        snapshot.fans = self.fans.read();
        snapshot
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}
