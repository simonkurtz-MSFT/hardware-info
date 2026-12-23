//! Data types shared by sensor readers and renderers.
//!
//! These types use `Option` for unavailable readings and explicit strings for
//! values that must remain understandable to users. They do not contain live
//! identifiers or machine-unique data.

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

/// Stable information Windows provides for a present display adapter or
/// compute accelerator. These fields describe the device and driver; they are
/// not live readings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcceleratorInfo {
    pub name: String,
    /// Windows device description, which can differ from the friendly name.
    pub description: Option<String>,
    pub manufacturer: Option<String>,
    pub driver_provider: Option<String>,
    pub driver_version: Option<String>,
}

/// Broad category reported for a local hardware adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    /// Adapter whose Windows description explicitly identifies Ethernet.
    Ethernet,
    /// Adapter whose Windows description explicitly identifies Wi-Fi.
    Wifi,
    /// Physical network adapter whose wired or wireless type is unclear.
    OtherNetwork,
    /// Bluetooth radio, excluding paired or nearby peripherals.
    Bluetooth,
}

impl AdapterKind {
    /// Stable machine-readable category.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Ethernet => "ethernet",
            Self::Wifi => "wifi",
            Self::OtherNetwork => "otherNetwork",
            Self::Bluetooth => "bluetooth",
        }
    }
}

/// Whether Windows completed a descriptive hardware inventory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InventoryAvailability {
    /// Windows could not enumerate this device class.
    #[default]
    Unavailable,
    /// Enumeration completed and found no matching hardware.
    NotDetected,
    /// Enumeration completed and found one or more matching devices.
    Available,
    /// Some devices or descriptive properties could not be inspected.
    Partial,
}

impl InventoryAvailability {
    /// Stable machine-readable state.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::NotDetected => "notDetected",
            Self::Available => "available",
            Self::Partial => "partial",
        }
    }
}

/// Descriptive, non-unique properties of one locally present adapter.
///
/// The model intentionally has no connection state, address, device instance
/// identifier, or peripheral details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareAdapter {
    /// Hardware category, without connection or communication state.
    pub kind: AdapterKind,
    /// Windows-provided adapter or model name.
    pub name: String,
    /// Additional Windows device description when it differs from `name`.
    pub description: Option<String>,
    /// Manufacturer Windows reports for the device.
    pub manufacturer: Option<String>,
    /// General bus enumerator name, such as `PCI` or `USB`.
    pub bus: Option<String>,
}

/// Adapters returned for one Windows device class.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdapterInventory {
    /// Descriptive records returned by Windows.
    pub adapters: Vec<HardwareAdapter>,
    /// Distinguishes an empty inventory from a failed or incomplete read.
    pub availability: InventoryAvailability,
}

/// Local wired, wireless, and Bluetooth hardware inventories.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkHardware {
    /// Physical network-class adapters with a recognized physical bus.
    pub network: AdapterInventory,
    /// Bluetooth radios only; paired or nearby peripherals are excluded.
    pub bluetooth: AdapterInventory,
}

/// Media types suggested only by a Windows-reported optical-drive name or
/// description. Unknown means the local description did not identify it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpticalDriveKind {
    Unknown,
    Cd,
    Dvd,
    BluRay,
}

impl OpticalDriveKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Optical drive",
            Self::Cd => "CD drive",
            Self::Dvd => "DVD drive",
            Self::BluRay => "Blu-ray drive",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Cd => "cd",
            Self::Dvd => "dvd",
            Self::BluRay => "bluRay",
        }
    }
}

/// A present optical drive with descriptive properties only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpticalDrive {
    pub kind: OpticalDriveKind,
    pub name: String,
    pub description: Option<String>,
    pub manufacturer: Option<String>,
    pub bus: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpticalDriveInventory {
    pub drives: Vec<OpticalDrive>,
    pub availability: InventoryAvailability,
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
    /// Compute accelerators, which are not necessarily NPUs.
    pub npus: Vec<String>,
    /// Additional stable details for present display adapters.
    pub gpu_details: Vec<AcceleratorInfo>,
    /// Additional stable details for present compute accelerators.
    pub npu_details: Vec<AcceleratorInfo>,
    /// Local descriptive details for present wired, wireless and Bluetooth
    /// hardware. Connection state and identifying addresses are not collected.
    pub network_hardware: NetworkHardware,
    /// Local descriptive inventory of present CD, DVD and Blu-ray hardware.
    pub optical_drives: OpticalDriveInventory,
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
    /// Batteries inserted in the Windows battery-class ports.
    pub batteries: Vec<Battery>,
    /// Whether battery enumeration was complete, empty, or unavailable.
    pub battery_availability: BatteryAvailability,
    /// System-wide power source reported by Windows.
    pub power_source: Option<PowerSource>,
    /// Charger wattage only when a supported source reports it.
    pub charger_watts: Option<u32>,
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
            || self.batteries != other.batteries
            || self.battery_availability != other.battery_availability
            || self.power_source != other.power_source
            || self.charger_watts != other.charger_watts
            || self.warnings != other.warnings
    }

    /// True when at least one fan reported a speed.
    pub fn has_fan_speed(&self) -> bool {
        self.fans.iter().any(|f| f.rpm.is_some())
    }
}

/// Result of attempting to enumerate battery-class ports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BatteryAvailability {
    /// No complete sample has been collected or the inventory could not be read.
    #[default]
    Unavailable,
    /// Every enumerated port was inspected and none held a battery.
    NoBattery,
    /// All enumerated ports were inspected.
    Available,
    /// Some ports or readings could not be inspected.
    Partial,
}

impl BatteryAvailability {
    /// Stable machine-readable inventory state.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::NoBattery => "noBattery",
            Self::Available => "available",
            Self::Partial => "partial",
        }
    }
}

/// Battery power state reported by Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryPowerState {
    Unknown,
    Charging,
    Charged,
    Discharging,
}

impl BatteryPowerState {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Charging => "Charging",
            Self::Charged => "Charged",
            Self::Discharging => "Discharging",
        }
    }
}

/// System-wide AC or battery power source reported by Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
}

impl PowerSource {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ac => "AC power",
            Self::Battery => "Battery power",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Ac => "ac",
            Self::Battery => "battery",
        }
    }
}

/// One present battery. Fields with no supported or plausible reading stay
/// `None`; the reader never substitutes an identifying serial or unique ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    pub label: String,
    pub charge_percent: Option<u32>,
    pub remaining_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub retention_percent: Option<u32>,
    pub power_state: BatteryPowerState,
    pub rate_mw: Option<i32>,
    pub temperature_tenth_kelvin: Option<u32>,
    pub estimated_minutes: Option<u32>,
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
