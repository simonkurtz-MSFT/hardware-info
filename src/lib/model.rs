//! Plain data types shared by the sensor readers and the renderers.

use crate::device::DeviceInfo;
use crate::hardware::Hardware;

/// The part of the machine a temperature sensor is attributed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Platform sensors that nothing ties to a specific component: board,
    /// skin, battery, charger and any zone the firmware does not name.
    System,
    Cpu,
    Gpu,
    Npu,
}

impl Group {
    /// Display order.
    pub const ALL: [Group; 4] = [Group::System, Group::Cpu, Group::Gpu, Group::Npu];

    /// Heading shown to the user.
    pub const fn name(self) -> &'static str {
        match self {
            Group::System => "System",
            Group::Cpu => "CPU",
            Group::Gpu => "GPU",
            Group::Npu => "NPU",
        }
    }

    /// Stable lowercase key used in the JSON output.
    pub const fn key(self) -> &'static str {
        match self {
            Group::System => "system",
            Group::Cpu => "cpu",
            Group::Gpu => "gpu",
            Group::Npu => "npu",
        }
    }
}

/// One temperature sensor. `celsius` is `None` when the platform reported a
/// value that is not a plausible temperature (for example a sentinel).
#[derive(Debug, Clone, PartialEq)]
pub struct Temperature {
    /// Stable identifier from the platform, such as `\_SB.TZ01`.
    pub id: String,
    /// Short label for display, such as `TZ01`.
    pub label: String,
    pub celsius: Option<f64>,
    /// Component the firmware's own name ties this sensor to, or
    /// [`Group::System`] when it names none.
    pub group: Group,
}

/// One fan. `rpm` is `None` when the fan exists but did not report a speed.
#[derive(Debug, Clone, PartialEq)]
pub struct Fan {
    pub label: String,
    pub rpm: Option<u32>,
}

/// Static facts about the machine, read once at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub device: DeviceInfo,
    pub cpu_name: String,
    pub logical_processors: u32,
    /// Display adapters (GPUs). Empty when Windows lists none.
    pub gpus: Vec<String>,
    /// Neural processing units. Empty when Windows lists none.
    pub npus: Vec<String>,
    /// Architecture this program was compiled for.
    pub build_arch: Arch,
    /// Architecture of the machine; differs from `build_arch` under emulation.
    pub native_arch: Arch,
    /// Processor, memory and mainboard details.
    pub hardware: Hardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
    Other,
}

impl Arch {
    pub const fn name(self) -> &'static str {
        match self {
            Arch::X64 => "x64",
            Arch::Arm64 => "ARM64",
            Arch::Other => "unknown",
        }
    }

    /// Architecture this binary was compiled for.
    pub const fn current_build() -> Arch {
        if cfg!(target_arch = "x86_64") {
            Arch::X64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Arm64
        } else {
            Arch::Other
        }
    }
}

/// Physical memory in use, rounded so that ordinary background activity does
/// not change the reading, and so redraw, every second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUse {
    pub used_mb: u32,
    /// Memory available to Windows, which is less than the installed total
    /// when hardware reserves some.
    pub total_mb: u32,
}

impl MemoryUse {
    const STEP_MB: u64 = 100;

    /// Builds a reading from byte counts, or `None` when they make no sense.
    pub fn from_bytes(total: u64, available: u64) -> Option<Self> {
        if total == 0 || available > total {
            return None;
        }
        let round = |bytes: u64| {
            let mb = bytes / (1024 * 1024);
            let rounded = (mb + Self::STEP_MB / 2) / Self::STEP_MB * Self::STEP_MB;
            u32::try_from(rounded).ok()
        };
        Some(Self {
            used_mb: round(total - available)?,
            total_mb: round(total)?,
        })
    }

    /// Percentage of the total in use, from 0 to 100.
    pub fn percent(&self) -> u32 {
        if self.total_mb == 0 {
            return 0;
        }
        (u64::from(self.used_mb) * 100 / u64::from(self.total_mb)).min(100) as u32
    }
}

/// Everything read in one sampling pass.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub temperatures: Vec<Temperature>,
    pub fans: Vec<Fan>,
    /// Source-specific availability or accuracy note, displayed with the fans.
    pub fan_note: Option<&'static str>,
    /// Current processor speed in MHz, when Windows reports one.
    pub cpu_mhz: Option<u32>,
    /// Physical memory in use, when Windows reports it.
    pub memory: Option<MemoryUse>,
    /// Human-readable problems encountered while sampling. Never contains
    /// anything beyond local diagnostic text.
    pub warnings: Vec<String>,
}

impl Snapshot {
    /// The highest valid temperature, if any sensor reported one.
    pub fn hottest(&self) -> Option<&Temperature> {
        self.temperatures
            .iter()
            .filter(|t| t.celsius.is_some())
            .max_by(|a, b| {
                a.celsius
                    .partial_cmp(&b.celsius)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    /// The sensors attributed to `group`, in display order.
    pub fn in_group(&self, group: Group) -> impl Iterator<Item = &Temperature> {
        self.temperatures.iter().filter(move |t| t.group == group)
    }

    /// True when `other` differs in anything but the live processor speed and
    /// memory use. Those two change on nearly every sample, so a view that
    /// does not show them has no reason to redraw when only they changed.
    pub fn differs_beyond_live(&self, other: &Snapshot) -> bool {
        self.temperatures != other.temperatures
            || self.fans != other.fans
            || self.fan_note != other.fan_note
            || self.warnings != other.warnings
    }

    /// True when at least one fan reported a speed.
    pub fn has_fan_speed(&self) -> bool {
        self.fans.iter().any(|f| f.rpm.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn memory_use_rounds_to_a_hundred_megabytes() {
        let reading = MemoryUse::from_bytes(16 * GB, 16 * GB - 9_437_000_000).unwrap();
        assert_eq!(reading.total_mb, 16400);
        assert_eq!(reading.used_mb, 9000);
        assert_eq!(reading.percent(), 54);
    }

    #[test]
    fn small_changes_do_not_change_the_reading() {
        let a = MemoryUse::from_bytes(16 * GB, 7 * GB).unwrap();
        let b = MemoryUse::from_bytes(16 * GB, 7 * GB - 20 * 1024 * 1024).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn live_readings_alone_are_not_a_structural_change() {
        let base = Snapshot {
            fans: vec![Fan {
                label: "ACPI fan 1".into(),
                rpm: Some(2000),
            }],
            ..Snapshot::default()
        };
        let live = Snapshot {
            cpu_mhz: Some(2400),
            memory: MemoryUse::from_bytes(16 * GB, 8 * GB),
            ..base.clone()
        };
        assert_ne!(base, live);
        assert!(!base.differs_beyond_live(&live));

        let mut faster = base.clone();
        faster.fans[0].rpm = Some(3000);
        assert!(base.differs_beyond_live(&faster));
        let warned = Snapshot {
            warnings: vec!["w".into()],
            ..base.clone()
        };
        assert!(base.differs_beyond_live(&warned));
    }

    #[test]
    fn memory_use_rejects_impossible_counts() {
        assert_eq!(MemoryUse::from_bytes(0, 0), None);
        assert_eq!(MemoryUse::from_bytes(GB, 2 * GB), None);
        let all_used = MemoryUse::from_bytes(GB, 0).unwrap();
        assert_eq!(all_used.percent(), 100);
    }
}
