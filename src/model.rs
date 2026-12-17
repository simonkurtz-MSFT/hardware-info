//! Plain data types shared by the sensor readers and the renderers.

use crate::device::DeviceInfo;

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

/// How much CPU and memory this program itself is using, already rounded to
/// the precision shown so that an unchanged display compares equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Tenths of a percent of the whole machine's CPU capacity, or `None`
    /// until a second reading exists to measure against.
    pub cpu_tenths: Option<u32>,
    /// Working set, in tenths of a megabyte.
    pub working_set_tenth_mb: u32,
    /// Private (committed) memory, in tenths of a megabyte.
    pub private_tenth_mb: u32,
}

/// Everything read in one sampling pass.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub temperatures: Vec<Temperature>,
    pub fans: Vec<Fan>,
    /// This program's own resource use. Only the window measures it.
    pub process: Option<ProcessUsage>,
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

    /// True when at least one fan reported a speed.
    pub fn has_fan_speed(&self) -> bool {
        self.fans.iter().any(|f| f.rpm.is_some())
    }
}
