//! Presentation logic shared by the window and the terminal tool, so the two
//! cannot disagree about what a snapshot means. Pure functions: no I/O.

use crate::model::{
    AdapterInventory, AdapterKind, BatteryAvailability, BatteryPowerState, Group,
    InventoryAvailability, MemoryUse, Snapshot, SystemInfo,
};
use crate::number_format::NumberFormat;
use crate::smbios::MemoryModule;
use crate::topology::{CacheGroup, CacheKind, Topology};

/// Formats a fan speed for display.
pub fn format_rpm(rpm: Option<u32>, numbers: &NumberFormat) -> String {
    match rpm {
        Some(value) => format!("{} RPM", numbers.integer(value)),
        None => "n/a".to_string(),
    }
}

/// Describes the machine's architecture, flagging emulation.
pub fn architecture_text(info: &SystemInfo) -> String {
    if info.build_arch == info.native_arch {
        format!("{} (native)", info.native_arch.name())
    } else {
        format!(
            "{} build running on {} (emulated)",
            info.build_arch.name(),
            info.native_arch.name()
        )
    }
}

/// Shown when the firmware reports no make or model.
pub const DEVICE_NOT_REPORTED: &str = "not reported by firmware";
/// Shown when Windows lists no such component.
pub const NOT_DETECTED: &str = "not detected";
/// Shown under a device name that looks like an unfilled factory template.
pub const PLACEHOLDER_NOTE: &str = "Placeholder from firmware, not a real model.";

/// One labelled line of a description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Empty for a continuation of the row above, such as a second GPU.
    pub label: &'static str,
    pub value: String,
    /// True when `value` says that nothing was found, so it can be dimmed.
    pub missing: bool,
}

impl Row {
    pub fn found(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            missing: false,
        }
    }

    pub fn missing(label: &'static str, value: &str) -> Self {
        Self {
            label,
            value: value.to_string(),
            missing: true,
        }
    }
}

/// Rows for a list of components, or one `not detected` row when it is empty.
fn component_rows(label: &'static str, names: &[String]) -> Vec<Row> {
    if names.is_empty() {
        return vec![Row::missing(label, NOT_DETECTED)];
    }
    names
        .iter()
        .enumerate()
        .map(|(i, name)| Row::found(if i == 0 { label } else { "" }, name.as_str()))
        .collect()
}

/// The lines that describe the machine, shared by the text report and the
/// window so they cannot disagree.
pub fn system_rows(info: &SystemInfo, numbers: &NumberFormat) -> Vec<Row> {
    let mut rows = Vec::new();
    match info.device.display_name() {
        Some(name) => {
            rows.push(Row::found("Device", name));
            if info.device.placeholder {
                rows.push(Row::missing("", PLACEHOLDER_NOTE));
            }
        }
        None => rows.push(Row::missing("Device", DEVICE_NOT_REPORTED)),
    }
    rows.push(Row::found("CPU", info.cpu_name.as_str()));
    rows.push(Row::found(
        "Processors",
        format!("{} logical", numbers.integer(info.logical_processors)),
    ));
    rows.extend(component_rows("GPU", &info.gpus));
    rows.extend(component_rows("NPU", &info.npus));
    rows.push(Row::found("Architecture", architecture_text(info)));
    rows
}

fn append_adapter_rows(rows: &mut Vec<Row>, inventory: &AdapterInventory, kinds: &[AdapterKind]) {
    for kind in kinds {
        let label = match kind {
            AdapterKind::Ethernet => "Ethernet",
            AdapterKind::Wifi => "Wi-Fi",
            AdapterKind::OtherNetwork => "Network adapter",
            AdapterKind::Bluetooth => "Bluetooth",
        };
        let adapters: Vec<_> = inventory
            .adapters
            .iter()
            .filter(|adapter| adapter.kind == *kind)
            .collect();
        if adapters.is_empty() {
            let missing = match inventory.availability {
                InventoryAvailability::Unavailable | InventoryAvailability::Partial => {
                    "unavailable"
                }
                InventoryAvailability::NotDetected | InventoryAvailability::Available => {
                    NOT_DETECTED
                }
            };
            rows.push(Row::missing(label, missing));
            continue;
        }
        for (index, adapter) in adapters.iter().enumerate() {
            rows.push(Row::found(
                if index == 0 { label } else { "" },
                adapter.name.as_str(),
            ));
            if let Some(description) = adapter
                .description
                .as_deref()
                .filter(|description| *description != adapter.name)
            {
                rows.push(Row::found("Description", description));
            }
            rows.push(match adapter.manufacturer.as_deref() {
                Some(manufacturer) => Row::found("Manufacturer", manufacturer),
                None => Row::missing("Manufacturer", "unavailable"),
            });
            rows.push(match adapter.bus.as_deref() {
                Some(bus) => Row::found("Bus", bus),
                None => Row::missing("Bus", "unavailable"),
            });
        }
    }
}

/// Describes wired, wireless, and other physical network adapters.
pub fn network_rows(info: &SystemInfo) -> Vec<Row> {
    let mut rows = Vec::new();
    append_adapter_rows(
        &mut rows,
        &info.network_hardware.network,
        &[
            AdapterKind::Ethernet,
            AdapterKind::Wifi,
            AdapterKind::OtherNetwork,
        ],
    );
    rows
}

/// Describes Bluetooth radios without listing paired or nearby peripherals.
pub fn bluetooth_rows(info: &SystemInfo) -> Vec<Row> {
    let mut rows = Vec::new();
    append_adapter_rows(
        &mut rows,
        &info.network_hardware.bluetooth,
        &[AdapterKind::Bluetooth],
    );
    rows
}

/// Describes present optical drives without inspecting media or disc contents.
pub fn optical_drive_rows(info: &SystemInfo) -> Vec<Row> {
    let inventory = &info.optical_drives;
    let mut rows = Vec::new();
    match inventory.availability {
        InventoryAvailability::Unavailable => rows.push(Row::missing(
            "Optical drives",
            "Optical-drive information unavailable",
        )),
        InventoryAvailability::NotDetected => {
            rows.push(Row::missing("Optical drives", "No optical drives detected"))
        }
        InventoryAvailability::Partial => rows.push(Row::missing(
            "Inventory",
            "Some optical-drive information is unavailable",
        )),
        InventoryAvailability::Available => {}
    }
    for (index, drive) in inventory.drives.iter().enumerate() {
        rows.push(Row::found(
            if index == 0 { "Optical drive" } else { "" },
            drive.name.as_str(),
        ));
        rows.push(Row::found("Type", drive.kind.name()));
        if let Some(description) = drive
            .description
            .as_deref()
            .filter(|description| *description != drive.name)
        {
            rows.push(Row::found("Description", description));
        }
        rows.push(match drive.manufacturer.as_deref() {
            Some(manufacturer) => Row::found("Manufacturer", manufacturer),
            None => Row::missing("Manufacturer", "unavailable"),
        });
        rows.push(match drive.bus.as_deref() {
            Some(bus) => Row::found("Bus", bus),
            None => Row::missing("Bus", "unavailable"),
        });
    }
    rows
}

/// A titled group of rows, such as the processor details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub heading: &'static str,
    pub rows: Vec<Row>,
    /// True when some of the rows come from the live snapshot and so change
    /// while the program runs.
    pub live: bool,
}

pub const CPU_HEADING: &str = "Central Processing Unit (CPU)";
pub const GPU_HEADING: &str = "Graphics Processing Unit (GPU)";
pub const NPU_HEADING: &str = "Neural Processing Unit (NPU)";

/// Detailed report sections in display order, including adapter inventories.
/// A section with nothing to say is left out, and so is any line whose value
/// the machine did not report, rather than shown empty.
pub fn detail_sections(
    info: &SystemInfo,
    snapshot: &Snapshot,
    numbers: &NumberFormat,
) -> Vec<Section> {
    let celsius = |value: Option<f64>| match value {
        Some(value) => format!("{} \u{b0}C", numbers.fixed(value, 1)),
        None => "n/a".to_string(),
    };
    let mut gpu = gpu_rows(info);
    let mut npu = npu_rows(info);
    if !info.gpus.is_empty() || !info.gpu_details.is_empty() {
        gpu.extend(accelerator_monitor_rows(snapshot, Group::Gpu, celsius));
    }
    if !info.npus.is_empty() || !info.npu_details.is_empty() {
        npu.extend(accelerator_monitor_rows(snapshot, Group::Npu, celsius));
    }
    [
        (CPU_HEADING, cpu_rows(info, snapshot, numbers), true),
        (GPU_HEADING, gpu, true),
        (NPU_HEADING, npu, true),
        ("Memory", memory_rows(info, snapshot, numbers), true),
        ("Mainboard and BIOS", mainboard_rows(info), false),
        ("Network", network_rows(info), false),
        ("Bluetooth", bluetooth_rows(info), false),
        ("Optical drives", optical_drive_rows(info), false),
    ]
    .into_iter()
    .filter(|(heading, rows, _)| {
        let graphics_missing =
            *heading == GPU_HEADING && info.gpus.is_empty() && info.gpu_details.is_empty();
        let npu_missing =
            *heading == NPU_HEADING && info.npus.is_empty() && info.npu_details.is_empty();
        let optical_missing = *heading == "Optical drives"
            && info.optical_drives.drives.is_empty()
            && info.optical_drives.availability != crate::model::InventoryAvailability::Partial;
        !rows.is_empty() && !graphics_missing && !npu_missing && !optical_missing
    })
    .map(|(heading, rows, live)| Section {
        heading,
        rows,
        live,
    })
    .collect()
}

fn plural(count: u32, noun: &str, numbers: &NumberFormat) -> String {
    let value = numbers.integer(count);
    if count == 1 {
        format!("{value} {noun}")
    } else {
        format!("{value} {noun}s")
    }
}

/// Formats a clock speed.
pub fn format_mhz(mhz: u32, numbers: &NumberFormat) -> String {
    format!("{} MHz", numbers.integer(mhz))
}

/// Formats a memory size given in MB.
pub fn format_size_mb(mb: u32, numbers: &NumberFormat) -> String {
    if mb < 1024 {
        format!("{} MB", numbers.integer(mb))
    } else if mb.is_multiple_of(1024) {
        format!("{} GB", numbers.integer(mb / 1024))
    } else {
        format!("{} GB", numbers.fixed(f64::from(mb) / 1024.0, 1))
    }
}

fn format_cache_size(bytes: u32, numbers: &NumberFormat) -> String {
    const MB: u32 = 1024 * 1024;
    if bytes.is_multiple_of(MB) {
        format!("{} MB", numbers.integer(bytes / MB))
    } else {
        format!("{} KB", numbers.integer(bytes.div_ceil(1024)))
    }
}

/// How a core class is named, from the number of classes Windows reports and
/// the class's position among them, highest first. Windows only ranks the
/// classes; with two the lower is the efficiency cores, and with three the
/// lowest is the low-power cores. Anything else is shown as its class number.
fn core_class_name(rank: usize, classes: usize, class: u8) -> String {
    match (classes, rank) {
        (2 | 3, 0) => "performance".to_string(),
        (2 | 3, 1) => "efficiency".to_string(),
        (3, 2) => "low-power".to_string(),
        _ => format!("class {class}"),
    }
}

fn cores_text(topology: &Topology, numbers: &NumberFormat) -> Option<String> {
    let cores = topology.cores();
    if cores == 0 {
        return None;
    }
    let mut text = format!(
        "{}, {}",
        plural(cores, "core", numbers),
        plural(topology.threads(), "thread", numbers)
    );
    let classes = topology.core_groups.len();
    if classes > 1 {
        let parts: Vec<String> = topology
            .core_groups
            .iter()
            .enumerate()
            .map(|(rank, group)| {
                format!(
                    "{} {}",
                    numbers.integer(group.cores),
                    core_class_name(rank, classes, group.efficiency_class)
                )
            })
            .collect();
        text.push_str(&format!(" ({})", parts.join(", ")));
    }
    Some(text)
}

fn cache_label(cache: &CacheGroup) -> Option<&'static str> {
    match (cache.level, cache.kind) {
        (1, CacheKind::Data) => Some("L1 data"),
        (1, CacheKind::Instruction) => Some("L1 instruction"),
        (1, CacheKind::Unified) => Some("L1 cache"),
        (2, _) => Some("L2 cache"),
        (3, _) => Some("L3 cache"),
        (4, _) => Some("L4 cache"),
        _ => None,
    }
}

/// One row per cache level and kind, such as `2 × 48 KB + 8 × 32 KB` for a
/// processor whose cores have different L1 sizes.
fn cache_rows(topology: &Topology, numbers: &NumberFormat) -> Vec<Row> {
    let mut rows: Vec<(&'static str, Vec<String>)> = Vec::new();
    for cache in &topology.caches {
        let Some(label) = cache_label(cache) else {
            continue;
        };
        let size = format_cache_size(cache.size_bytes, numbers);
        let part = if cache.count == 1 {
            size
        } else {
            format!("{} \u{d7} {size}", numbers.integer(cache.count))
        };
        match rows.iter_mut().find(|(existing, _)| *existing == label) {
            Some((_, parts)) => parts.push(part),
            None => rows.push((label, vec![part])),
        }
    }
    rows.into_iter()
        .map(|(label, parts)| Row::found(label, parts.join(" + ")))
        .collect()
}

/// The processor details. `Current clock` comes from the live snapshot, the
/// rest from the static readings.
pub fn processor_rows(info: &SystemInfo, snapshot: &Snapshot, numbers: &NumberFormat) -> Vec<Row> {
    let processor = &info.hardware.processor;
    let mut rows = Vec::new();
    if let Some(vendor) = &processor.vendor {
        rows.push(Row::found("Vendor", vendor.as_str()));
    }
    if let Some(identification) = &processor.identification {
        rows.push(Row::found("Identifier", identification.as_str()));
    }
    if let Some(text) = cores_text(&processor.topology, numbers) {
        rows.push(Row::found("Cores", text));
    }
    for (label, mhz) in [
        ("Base clock", processor.base_mhz),
        ("Current clock", snapshot.cpu_mhz),
        ("Maximum clock", processor.max_mhz),
        ("External clock", processor.external_mhz),
    ] {
        if let Some(mhz) = mhz {
            rows.push(Row::found(label, format_mhz(mhz, numbers)));
        }
    }
    rows.extend(cache_rows(&processor.topology, numbers));
    if !processor.instruction_sets.is_empty() {
        rows.push(Row::found(
            "Instruction sets",
            processor.instruction_sets.join(", "),
        ));
    }
    rows
}

/// CPU model followed by its available processor details.
pub fn cpu_rows(info: &SystemInfo, snapshot: &Snapshot, numbers: &NumberFormat) -> Vec<Row> {
    let mut rows = vec![Row::found("Model", &info.cpu_name)];
    rows.extend(processor_rows(info, snapshot, numbers));
    rows
}

/// The distinct values of `pick` over `modules`, in first-seen order.
fn distinct(
    modules: &[&MemoryModule],
    pick: impl Fn(&MemoryModule) -> Option<&'static str>,
) -> Vec<&'static str> {
    let mut seen: Vec<&'static str> = Vec::new();
    for module in modules {
        if let Some(value) = pick(module)
            && !seen.contains(&value)
        {
            seen.push(value);
        }
    }
    seen
}

fn installed_text(populated: &[&MemoryModule], numbers: &NumberFormat) -> Option<String> {
    if populated.is_empty() {
        return None;
    }
    let count = plural(populated.len() as u32, "module", numbers);
    let sizes: Option<Vec<u32>> = populated.iter().map(|m| m.size_mb).collect();
    Some(match sizes {
        Some(sizes) => format!("{} in {count}", format_size_mb(sizes.iter().sum(), numbers)),
        None => count,
    })
}

fn memory_type_text(populated: &[&MemoryModule]) -> Option<String> {
    let mut parts = distinct(populated, |m| m.kind);
    parts.extend(distinct(populated, |m| m.form));
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Transfer rates are shown in MT/s, the unit memory makers rate modules in.
/// It is not the clock in MHz, which for double-data-rate memory is half.
fn memory_speed_text(populated: &[&MemoryModule], numbers: &NumberFormat) -> Option<String> {
    let fastest =
        |pick: fn(&MemoryModule) -> Option<u32>| populated.iter().filter_map(|m| pick(m)).max();
    let configured = fastest(|m| m.configured_mts);
    let rated = fastest(|m| m.rated_mts);
    match (configured, rated) {
        (Some(c), Some(r)) if c != r => Some(format!(
            "{} MT/s (rated {} MT/s)",
            numbers.integer(c),
            numbers.integer(r)
        )),
        (Some(c), _) => Some(format!("{} MT/s", numbers.integer(c))),
        (None, Some(r)) => Some(format!("{} MT/s (rated)", numbers.integer(r))),
        (None, None) => None,
    }
}

fn memory_use_text(usage: MemoryUse, numbers: &NumberFormat) -> String {
    format!(
        "{} of {} ({}%)",
        format_size_mb(usage.used_mb, numbers),
        format_size_mb(usage.total_mb, numbers),
        numbers.integer(usage.percent())
    )
}

/// How one kind of module reads, with its slot name when it stands alone and
/// a count when several identical ones are listed together.
fn module_text(module: &MemoryModule, count: u32, numbers: &NumberFormat) -> String {
    let prefix = module
        .locator
        .as_deref()
        .filter(|_| count == 1)
        .map(|locator| format!("{locator}: "))
        .unwrap_or_default();
    if !module.populated {
        return if count == 1 {
            format!("{prefix}empty")
        } else {
            format!("{} empty slots", numbers.integer(count))
        };
    }
    let size = module.size_mb.map_or_else(
        || "size not reported".to_string(),
        |size| format_size_mb(size, numbers),
    );
    let make = [
        module.manufacturer.as_deref(),
        module.part_number.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let description = if make.is_empty() {
        size
    } else {
        format!("{size}, {make}")
    };
    if count == 1 {
        format!("{prefix}{description}")
    } else {
        format!("{} \u{d7} {description}", numbers.integer(count))
    }
}

/// Lists modules that differ individually, by slot name, and merges
/// identical ones, such as the eight memory devices of a soldered design.
fn module_rows(modules: &[MemoryModule], numbers: &NumberFormat) -> Vec<Row> {
    let mut groups: Vec<(&MemoryModule, u32)> = Vec::new();
    for module in modules {
        let same = |other: &MemoryModule| {
            other.populated == module.populated
                && other.size_mb == module.size_mb
                && other.manufacturer == module.manufacturer
                && other.part_number == module.part_number
        };
        match groups.iter_mut().find(|(first, _)| same(first)) {
            Some((_, count)) => *count += 1,
            None => groups.push((module, 1)),
        }
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(index, (module, count))| {
            let label = if index == 0 { "Modules" } else { "" };
            Row::found(label, module_text(module, count, numbers))
        })
        .collect()
}

/// The memory details: what is installed, from the firmware, and what is in
/// use now, from the live snapshot.
pub fn memory_rows(info: &SystemInfo, snapshot: &Snapshot, numbers: &NumberFormat) -> Vec<Row> {
    let modules = &info.hardware.memory;
    let populated: Vec<&MemoryModule> = modules.iter().filter(|m| m.populated).collect();
    let mut rows = Vec::new();
    if let Some(text) = installed_text(&populated, numbers) {
        rows.push(Row::found("Installed", text));
    }
    if let Some(text) = memory_type_text(&populated) {
        rows.push(Row::found("Type", text));
    }
    if let Some(text) = memory_speed_text(&populated, numbers) {
        rows.push(Row::found("Speed", text));
    }
    if let Some(usage) = snapshot.memory {
        rows.push(Row::found("In use", memory_use_text(usage, numbers)));
    }
    rows.extend(module_rows(modules, numbers));
    rows
}

/// The mainboard and BIOS lines the firmware filled in.
pub fn mainboard_rows(info: &SystemInfo) -> Vec<Row> {
    let board = &info.hardware.board;
    [
        ("Maker", &board.manufacturer),
        ("Model", &board.model),
        ("Version", &board.version),
        ("BIOS vendor", &board.bios_vendor),
        ("BIOS version", &board.bios_version),
        ("BIOS date", &board.bios_date),
    ]
    .into_iter()
    .filter_map(|(label, value)| value.as_deref().map(|text| Row::found(label, text)))
    .collect()
}

fn accelerator_rows(
    label: &'static str,
    names: &[String],
    details: &[crate::model::AcceleratorInfo],
) -> Vec<Row> {
    if names.is_empty() && details.is_empty() {
        return vec![Row::missing(label, NOT_DETECTED)];
    }
    let count = names.len().max(details.len());
    let mut rows = Vec::new();
    for i in 0..count {
        let name = details
            .get(i)
            .map(|detail| detail.name.as_str())
            .or_else(|| names.get(i).map(String::as_str));
        let Some(name) = name else {
            continue;
        };
        rows.push(Row::found(if i == 0 { label } else { "" }, name));
        if let Some(detail) = details.get(i) {
            if let Some(description) = &detail.description
                && !description.eq_ignore_ascii_case(name)
            {
                rows.push(Row::found("", format!("Description: {description}")));
            }
            if let Some(manufacturer) = &detail.manufacturer {
                rows.push(Row::found("", format!("Manufacturer: {manufacturer}")));
            }
            if let Some(provider) = &detail.driver_provider {
                rows.push(Row::found("", format!("Driver provider: {provider}")));
            }
            if let Some(driver) = &detail.driver_version {
                rows.push(Row::found("", format!("Driver version: {driver}")));
            } else {
                rows.push(Row::missing("", "Driver version: unavailable"));
            }
        }
    }
    rows
}

/// Graphics-adapter details.
pub fn gpu_rows(info: &SystemInfo) -> Vec<Row> {
    accelerator_rows("Adapter", &info.gpus, &info.gpu_details)
}

/// Compute-accelerator details for devices Windows lists as NPUs. Without
/// confirmed NPU identification or a vendor-neutral reading, capabilities and
/// live metrics are left out rather than inferred.
pub fn npu_rows(info: &SystemInfo) -> Vec<Row> {
    let mut rows = accelerator_rows("Accelerator", &info.npus, &info.npu_details);
    if !info.npus.is_empty() || !info.npu_details.is_empty() {
        rows.push(Row::found("Type", "Compute accelerator; NPU not confirmed"));
    }
    rows
}

fn estimate_time_text(
    state: BatteryPowerState,
    minutes: Option<u32>,
    numbers: &NumberFormat,
) -> String {
    match (state, minutes) {
        (_, None) => "unavailable".to_string(),
        (BatteryPowerState::Charging, Some(minutes)) => {
            format!("Estimated: {} min to full", numbers.integer(minutes))
        }
        (BatteryPowerState::Discharging, Some(minutes)) => {
            format!("Estimated: {} min remaining", numbers.integer(minutes))
        }
        (_, Some(_)) => "unavailable".to_string(),
    }
}

/// Power and battery details for the left-column card.
///
/// Each detected battery has a heading followed by charge, remaining capacity,
/// design capacity, full capacity, cycles, retention, state, rate and time
/// rows, including missing rows. The window uses this order for visibility
/// history; the values themselves are never retained.
pub fn battery_rows(snapshot: &Snapshot, numbers: &NumberFormat) -> Vec<Row> {
    if snapshot.batteries.is_empty() {
        let mut rows = Vec::new();
        power_source_row(&mut rows, snapshot);
        rows.extend([
            Row::missing(
                "Battery",
                if snapshot.battery_availability == BatteryAvailability::NoBattery {
                    "No battery detected"
                } else {
                    "Battery information unavailable"
                },
            ),
            Row::missing("Charger", "Wattage unavailable"),
        ]);
        return rows;
    }
    let mut rows = Vec::new();
    power_source_row(&mut rows, snapshot);
    if snapshot.battery_availability == BatteryAvailability::Partial {
        rows.push(Row::missing(
            "Battery",
            "Some battery information is unavailable",
        ));
    }
    if let Some(watts) = snapshot.charger_watts {
        rows.push(Row::found(
            "Charger",
            format!("{} W (reported)", numbers.integer(watts)),
        ));
    } else {
        rows.push(Row::missing("Charger", "Wattage unavailable"));
    }
    for battery in &snapshot.batteries {
        rows.push(Row::found("Battery", &battery.label));
        if let Some(percent) = battery.charge_percent {
            rows.push(Row::found(
                "",
                format!("{}% charge", numbers.integer(percent)),
            ));
        } else {
            rows.push(Row::missing("", "Charge unavailable"));
        }
        if let Some(remaining) = battery.remaining_mwh {
            rows.push(Row::found(
                "",
                format!("{} mWh remaining", numbers.integer(remaining)),
            ));
        } else {
            rows.push(Row::missing("", "Remaining capacity unavailable"));
        }
        if let Some(design) = battery.design_mwh {
            rows.push(Row::found(
                "Design",
                format!("{} mWh", numbers.integer(design)),
            ));
        } else {
            rows.push(Row::missing("Design", "unavailable"));
        }
        if let Some(full) = battery.full_mwh {
            rows.push(Row::found(
                "Full charge",
                format!("{} mWh", numbers.integer(full)),
            ));
        } else {
            rows.push(Row::missing("Full charge", "unavailable"));
        }
        if let Some(cycles) = battery.cycle_count {
            rows.push(Row::found("Cycles", numbers.integer(cycles)));
        } else {
            rows.push(Row::missing("Cycles", "unavailable"));
        }
        if let Some(retention) = battery.retention_percent {
            rows.push(Row::found(
                "",
                format!(
                    "~{}% capacity-retention estimate",
                    numbers.integer(retention)
                ),
            ));
        } else {
            rows.push(Row::missing("", "Capacity-retention estimate unavailable"));
        }
        rows.push(Row::found("", battery.power_state.name().to_string()));
        if let Some(rate) = battery.rate_mw {
            rows.push(Row::found(
                "",
                format!(
                    "{} W battery rate",
                    numbers.fixed(f64::from(rate) / 1000.0, 2)
                ),
            ));
        } else {
            rows.push(Row::missing("", "Charge/discharge rate unavailable"));
        }
        if battery.estimated_minutes.is_some() {
            rows.push(Row::found(
                "",
                estimate_time_text(battery.power_state, battery.estimated_minutes, numbers),
            ));
        } else {
            rows.push(Row::missing("", "Time estimate unavailable"));
        }
    }
    rows
}

fn power_source_row(rows: &mut Vec<Row>, snapshot: &Snapshot) {
    rows.push(match snapshot.power_source {
        Some(source) => Row::found("Power source", source.name()),
        None => Row::missing("Power source", "unavailable"),
    });
}

/// Readings are group-wide and never attributed to a particular device.
pub fn accelerator_monitor_rows(
    snapshot: &Snapshot,
    group: Group,
    format_temperature: impl Fn(Option<f64>) -> String,
) -> Vec<Row> {
    let mut rows = vec![
        Row::missing("Clock", "not collected"),
        Row::missing("Utilization", "not collected"),
        Row::missing("Memory", "not collected"),
        Row::missing("Power", "not collected"),
        Row::missing("Fan speed", "not attributed"),
    ];
    let mut zones = snapshot.in_group(group).peekable();
    if zones.peek().is_none() {
        rows.push(Row::missing("Firmware zone", "not found"));
    } else {
        rows.extend(zones.map(|zone| {
            let value = format!(
                "{}: {} (not per-device)",
                zone.label,
                format_temperature(zone.celsius)
            );
            if zone.celsius.is_some() {
                Row::found("Firmware zone", value)
            } else {
                Row {
                    label: "Firmware zone",
                    value,
                    missing: true,
                }
            }
        }));
    }
    rows
}

/// Explains a missing speed or a limitation of the source that reported it.
pub fn fan_explanation(snapshot: &Snapshot) -> Option<&'static str> {
    if snapshot.fan_note.is_some() {
        snapshot.fan_note
    } else if snapshot.has_fan_speed() {
        None
    } else if snapshot.fans.is_empty() {
        Some("No fan speed is available through a supported interface.")
    } else {
        Some("A fan device exists, but no speed could be read through ACPI.")
    }
}

/// The groups that have at least one sensor, in display order. Empty groups
/// are left out rather than shown as empty headings.
pub fn visible_groups(snapshot: &Snapshot) -> Vec<Group> {
    Group::ALL
        .into_iter()
        .filter(|&group| snapshot.in_group(group).next().is_some())
        .collect()
}

/// Explains how sensors were assigned to groups, or `None` when there are no
/// sensors or every group has some.
pub fn group_explanation(snapshot: &Snapshot) -> Option<&'static str> {
    let all_attributed = [Group::Cpu, Group::Gpu, Group::Npu]
        .into_iter()
        .all(|group| snapshot.in_group(group).next().is_some());
    if snapshot.temperatures.is_empty() || all_attributed {
        None
    } else {
        Some(
            "Windows does not say which component a zone measures. A zone is listed \
             under CPU, GPU or NPU only when its firmware name says so; the rest \
             are System.",
        )
    }
}

#[cfg(test)]
#[path = "tests/report.rs"]
mod tests;
