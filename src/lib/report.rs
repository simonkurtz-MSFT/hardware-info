//! Presentation logic shared by the window and the terminal tool, so the two
//! cannot disagree about what a snapshot means. Pure functions: no I/O.

use crate::model::{Group, MemoryUse, Snapshot, SystemInfo};
use crate::smbios::MemoryModule;
use crate::topology::{CacheGroup, CacheKind, Topology};

/// Formats a fan speed for display.
pub fn format_rpm(rpm: Option<u32>) -> String {
    match rpm {
        Some(value) => format!("{value} RPM"),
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
pub fn system_rows(info: &SystemInfo) -> Vec<Row> {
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
        format!("{} logical", info.logical_processors),
    ));
    rows.extend(component_rows("GPU", &info.gpus));
    rows.extend(component_rows("NPU", &info.npus));
    rows.push(Row::found("Architecture", architecture_text(info)));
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

/// The processor, memory and mainboard sections, in display order. A section
/// with nothing to say is left out, and so is any line whose value the
/// machine did not report, rather than shown empty.
pub fn detail_sections(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Section> {
    [
        ("Processor", processor_rows(info, snapshot), true),
        ("Memory", memory_rows(info, snapshot), true),
        ("Mainboard and BIOS", mainboard_rows(info), false),
    ]
    .into_iter()
    .filter(|(_, rows, _)| !rows.is_empty())
    .map(|(heading, rows, live)| Section {
        heading,
        rows,
        live,
    })
    .collect()
}

fn plural(count: u32, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// Formats a clock speed.
pub fn format_mhz(mhz: u32) -> String {
    format!("{mhz} MHz")
}

/// Formats a memory size given in MB.
pub fn format_size_mb(mb: u32) -> String {
    if mb < 1024 {
        format!("{mb} MB")
    } else if mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else {
        format!("{:.1} GB", f64::from(mb) / 1024.0)
    }
}

fn format_cache_size(bytes: u32) -> String {
    const MB: u32 = 1024 * 1024;
    if bytes.is_multiple_of(MB) {
        format!("{} MB", bytes / MB)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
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

fn cores_text(topology: &Topology) -> Option<String> {
    let cores = topology.cores();
    if cores == 0 {
        return None;
    }
    let mut text = format!(
        "{}, {}",
        plural(cores, "core"),
        plural(topology.threads(), "thread")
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
                    group.cores,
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
fn cache_rows(topology: &Topology) -> Vec<Row> {
    let mut rows: Vec<(&'static str, Vec<String>)> = Vec::new();
    for cache in &topology.caches {
        let Some(label) = cache_label(cache) else {
            continue;
        };
        let size = format_cache_size(cache.size_bytes);
        let part = if cache.count == 1 {
            size
        } else {
            format!("{} \u{d7} {size}", cache.count)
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
pub fn processor_rows(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Row> {
    let processor = &info.hardware.processor;
    let mut rows = Vec::new();
    if let Some(vendor) = &processor.vendor {
        rows.push(Row::found("Vendor", vendor.as_str()));
    }
    if let Some(identification) = &processor.identification {
        rows.push(Row::found("Identifier", identification.as_str()));
    }
    if let Some(text) = cores_text(&processor.topology) {
        rows.push(Row::found("Cores", text));
    }
    for (label, mhz) in [
        ("Base clock", processor.base_mhz),
        ("Current clock", snapshot.cpu_mhz),
        ("Maximum clock", processor.max_mhz),
        ("External clock", processor.external_mhz),
    ] {
        if let Some(mhz) = mhz {
            rows.push(Row::found(label, format_mhz(mhz)));
        }
    }
    rows.extend(cache_rows(&processor.topology));
    if !processor.instruction_sets.is_empty() {
        rows.push(Row::found(
            "Instruction sets",
            processor.instruction_sets.join(", "),
        ));
    }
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

fn installed_text(populated: &[&MemoryModule]) -> Option<String> {
    if populated.is_empty() {
        return None;
    }
    let count = plural(populated.len() as u32, "module");
    let sizes: Option<Vec<u32>> = populated.iter().map(|m| m.size_mb).collect();
    Some(match sizes {
        Some(sizes) => format!("{} in {count}", format_size_mb(sizes.iter().sum())),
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
fn memory_speed_text(populated: &[&MemoryModule]) -> Option<String> {
    let fastest =
        |pick: fn(&MemoryModule) -> Option<u32>| populated.iter().filter_map(|m| pick(m)).max();
    let configured = fastest(|m| m.configured_mts);
    let rated = fastest(|m| m.rated_mts);
    match (configured, rated) {
        (Some(c), Some(r)) if c != r => Some(format!("{c} MT/s (rated {r} MT/s)")),
        (Some(c), _) => Some(format!("{c} MT/s")),
        (None, Some(r)) => Some(format!("{r} MT/s (rated)")),
        (None, None) => None,
    }
}

fn memory_use_text(usage: MemoryUse) -> String {
    format!(
        "{} of {} ({}%)",
        format_size_mb(usage.used_mb),
        format_size_mb(usage.total_mb),
        usage.percent()
    )
}

/// How one kind of module reads, with its slot name when it stands alone and
/// a count when several identical ones are listed together.
fn module_text(module: &MemoryModule, count: u32) -> String {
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
            format!("{count} empty slots")
        };
    }
    let size = module
        .size_mb
        .map_or_else(|| "size not reported".to_string(), format_size_mb);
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
        format!("{count} \u{d7} {description}")
    }
}

/// Lists modules that differ individually, by slot name, and merges
/// identical ones, such as the eight memory devices of a soldered design.
fn module_rows(modules: &[MemoryModule]) -> Vec<Row> {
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
            Row::found(label, module_text(module, count))
        })
        .collect()
}

/// The memory details: what is installed, from the firmware, and what is in
/// use now, from the live snapshot.
pub fn memory_rows(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Row> {
    let modules = &info.hardware.memory;
    let populated: Vec<&MemoryModule> = modules.iter().filter(|m| m.populated).collect();
    let mut rows = Vec::new();
    if let Some(text) = installed_text(&populated) {
        rows.push(Row::found("Installed", text));
    }
    if let Some(text) = memory_type_text(&populated) {
        rows.push(Row::found("Type", text));
    }
    if let Some(text) = memory_speed_text(&populated) {
        rows.push(Row::found("Speed", text));
    }
    if let Some(usage) = snapshot.memory {
        rows.push(Row::found("In use", memory_use_text(usage)));
    }
    rows.extend(module_rows(modules));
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
mod tests {
    use super::*;
    use crate::device::DeviceInfo;
    use crate::hardware::{Board, Hardware, Processor};
    use crate::model::{Arch, Fan, Temperature};
    use crate::topology::CoreGroup;

    fn info() -> SystemInfo {
        SystemInfo {
            device: DeviceInfo::from_firmware(Some("Contoso"), Some("Laptop 7"), None),
            cpu_name: "Test CPU".into(),
            logical_processors: 8,
            gpus: vec!["Test GPU".into()],
            npus: vec!["Test NPU".into()],
            build_arch: Arch::X64,
            native_arch: Arch::X64,
            hardware: Hardware::default(),
        }
    }

    fn values(rows: &[Row], label: &str) -> Vec<String> {
        rows.iter()
            .filter(|row| row.label == label)
            .map(|row| row.value.clone())
            .collect()
    }

    fn grouped(id: &str, label: &str, celsius: Option<f64>, group: Group) -> Temperature {
        Temperature {
            id: id.into(),
            label: label.into(),
            celsius,
            group,
        }
    }

    fn grouped_snapshot() -> Snapshot {
        Snapshot {
            temperatures: vec![
                grouped("\\_TZ.CPUZ", "CPUZ", Some(70.0), Group::Cpu),
                grouped("\\_SB.TZ01", "TZ01", Some(41.0), Group::System),
                grouped("\\_SB.TZ02", "TZ02", None, Group::System),
            ],
            ..Snapshot::default()
        }
    }

    #[test]
    fn formats_fan_speeds_and_missing_readings() {
        assert_eq!(format_rpm(Some(3200)), "3200 RPM");
        assert_eq!(format_rpm(None), "n/a");
    }

    #[test]
    fn flags_emulation_in_the_architecture_text() {
        let mut machine = info();
        assert_eq!(architecture_text(&machine), "x64 (native)");
        machine.native_arch = Arch::Arm64;
        assert_eq!(
            architecture_text(&machine),
            "x64 build running on ARM64 (emulated)"
        );
    }

    #[test]
    fn explains_missing_fan_speed_only_when_none_is_reported() {
        let mut snapshot = Snapshot::default();
        assert!(fan_explanation(&snapshot).unwrap().contains("No fan speed"));

        snapshot.fans.push(Fan {
            label: "ACPI fan 1".into(),
            rpm: None,
        });
        assert!(
            fan_explanation(&snapshot)
                .unwrap()
                .contains("no speed could be read through ACPI")
        );

        snapshot.fans[0].rpm = Some(2400);
        assert_eq!(fan_explanation(&snapshot), None);
    }

    #[test]
    fn system_rows_name_every_component() {
        let rows = system_rows(&info());
        assert_eq!(values(&rows, "Device"), ["Contoso Laptop 7"]);
        assert_eq!(values(&rows, "CPU"), ["Test CPU"]);
        assert_eq!(values(&rows, "GPU"), ["Test GPU"]);
        assert_eq!(values(&rows, "NPU"), ["Test NPU"]);
        assert!(rows.iter().all(|row| !row.missing));
    }

    #[test]
    fn system_rows_say_so_when_a_component_is_absent() {
        let mut machine = info();
        machine.device = DeviceInfo::default();
        machine.gpus.clear();
        machine.npus.clear();
        let rows = system_rows(&machine);
        assert_eq!(values(&rows, "Device"), [DEVICE_NOT_REPORTED]);
        assert_eq!(values(&rows, "GPU"), [NOT_DETECTED]);
        assert_eq!(values(&rows, "NPU"), [NOT_DETECTED]);
        let missing = rows.iter().filter(|row| row.missing).count();
        assert_eq!(missing, 3);
    }

    #[test]
    fn system_rows_list_each_adapter_and_flag_a_placeholder_model() {
        let mut machine = info();
        machine.gpus = vec!["GPU A".into(), "GPU B".into()];
        machine.device = DeviceInfo::from_firmware(Some("OEM"), Some("System Product Name"), None);
        let rows = system_rows(&machine);
        let gpu_rows: Vec<_> = rows
            .iter()
            .filter(|r| r.value.starts_with("GPU "))
            .collect();
        assert_eq!(gpu_rows.len(), 2);
        assert_eq!(gpu_rows[0].label, "GPU");
        assert_eq!(gpu_rows[1].label, "");
        assert!(rows.iter().any(|row| row.value == PLACEHOLDER_NOTE));
    }

    #[test]
    fn only_groups_with_sensors_are_visible() {
        assert_eq!(visible_groups(&Snapshot::default()), []);
        assert_eq!(
            visible_groups(&grouped_snapshot()),
            [Group::System, Group::Cpu]
        );
        let gpu_only = Snapshot {
            temperatures: vec![grouped("\\_TZ.GFXZ", "GFXZ", None, Group::Gpu)],
            ..Snapshot::default()
        };
        assert_eq!(visible_groups(&gpu_only), [Group::Gpu]);
    }

    #[test]
    fn group_explanation_is_only_given_when_it_applies() {
        assert_eq!(group_explanation(&Snapshot::default()), None, "no sensors");
        assert!(group_explanation(&grouped_snapshot()).is_some());

        let all = Snapshot {
            temperatures: vec![
                grouped("a", "A", Some(1.0), Group::Cpu),
                grouped("b", "B", Some(1.0), Group::Gpu),
                grouped("c", "C", Some(1.0), Group::Npu),
            ],
            ..Snapshot::default()
        };
        assert_eq!(group_explanation(&all), None);
    }

    fn group(class: u8, cores: u32, threads: u32) -> CoreGroup {
        CoreGroup {
            efficiency_class: class,
            cores,
            threads,
        }
    }

    fn cache(level: u8, kind: CacheKind, kb: u32, count: u32) -> CacheGroup {
        CacheGroup {
            level,
            kind,
            size_bytes: kb * 1024,
            count,
        }
    }

    fn module(locator: &str, size_mb: u32) -> MemoryModule {
        MemoryModule {
            locator: Some(locator.into()),
            populated: true,
            size_mb: Some(size_mb),
            kind: Some("DDR5"),
            form: Some("SO-DIMM"),
            rated_mts: Some(5600),
            configured_mts: Some(5200),
            manufacturer: Some("Contoso Memory".into()),
            part_number: Some("CT8G".into()),
        }
    }

    fn rows_text(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| format!("{}|{}", row.label, row.value))
            .collect()
    }

    #[test]
    fn a_machine_that_reports_nothing_has_no_detail_sections() {
        assert_eq!(detail_sections(&info(), &Snapshot::default()), []);
    }

    #[test]
    fn processor_rows_describe_a_hybrid_processor() {
        let mut machine = info();
        machine.hardware.processor = Processor {
            vendor: Some("GenuineContoso".into()),
            identification: Some("Contoso64 Family 6 Model 1 Stepping 2".into()),
            base_mhz: Some(1700),
            max_mhz: Some(4900),
            external_mhz: Some(100),
            topology: Topology {
                core_groups: vec![group(2, 2, 4), group(1, 8, 8), group(0, 2, 2)],
                caches: vec![
                    cache(1, CacheKind::Data, 48, 2),
                    cache(1, CacheKind::Data, 32, 8),
                    cache(1, CacheKind::Instruction, 64, 10),
                    cache(2, CacheKind::Unified, 2048, 2),
                    cache(3, CacheKind::Unified, 12288, 1),
                ],
            },
            instruction_sets: vec!["AVX", "AVX2"],
        };
        let snapshot = Snapshot {
            cpu_mhz: Some(2400),
            ..Snapshot::default()
        };
        assert_eq!(
            rows_text(&processor_rows(&machine, &snapshot)),
            [
                "Vendor|GenuineContoso",
                "Identifier|Contoso64 Family 6 Model 1 Stepping 2",
                "Cores|12 cores, 14 threads (2 performance, 8 efficiency, 2 low-power)",
                "Base clock|1700 MHz",
                "Current clock|2400 MHz",
                "Maximum clock|4900 MHz",
                "External clock|100 MHz",
                "L1 data|2 \u{d7} 48 KB + 8 \u{d7} 32 KB",
                "L1 instruction|10 \u{d7} 64 KB",
                "L2 cache|2 \u{d7} 2 MB",
                "L3 cache|12 MB",
                "Instruction sets|AVX, AVX2",
            ]
        );
    }

    #[test]
    fn processor_rows_leave_out_what_is_unknown() {
        let mut machine = info();
        machine.hardware.processor.vendor = Some("GenuineContoso".into());
        machine.hardware.processor.topology.core_groups = vec![group(0, 1, 1)];
        assert_eq!(
            rows_text(&processor_rows(&machine, &Snapshot::default())),
            ["Vendor|GenuineContoso", "Cores|1 core, 1 thread"],
            "no class mix for one class, and no clock rows without a clock"
        );
    }

    #[test]
    fn unranked_core_classes_are_shown_as_their_number() {
        let mut machine = info();
        machine.hardware.processor.topology.core_groups = vec![
            group(3, 1, 2),
            group(2, 1, 1),
            group(1, 1, 1),
            group(0, 1, 1),
        ];
        let rows = processor_rows(&machine, &Snapshot::default());
        assert_eq!(
            rows[0].value,
            "4 cores, 5 threads (1 class 3, 1 class 2, 1 class 1, 1 class 0)"
        );
    }

    #[test]
    fn memory_rows_describe_installed_modules_and_use() {
        let mut machine = info();
        machine.hardware.memory = vec![module("DIMM A1", 8192), module("DIMM B1", 4096)];
        let snapshot = Snapshot {
            memory: MemoryUse::from_bytes(16 << 30, 7 << 30),
            ..Snapshot::default()
        };
        assert_eq!(
            rows_text(&memory_rows(&machine, &snapshot)),
            [
                "Installed|12 GB in 2 modules",
                "Type|DDR5, SO-DIMM",
                "Speed|5200 MT/s (rated 5600 MT/s)",
                "In use|9.0 GB of 16.0 GB (56%)",
                "Modules|DIMM A1: 8 GB, Contoso Memory CT8G",
                "|DIMM B1: 4 GB, Contoso Memory CT8G",
            ]
        );
    }

    #[test]
    fn identical_modules_are_listed_once_with_a_count() {
        let mut machine = info();
        let mut empty = module("DIMM C1", 0);
        empty.populated = false;
        empty.size_mb = None;
        let mut also_empty = empty.clone();
        also_empty.locator = Some("DIMM D1".into());
        machine.hardware.memory = vec![
            module("DIMM A1", 8192),
            module("DIMM B1", 8192),
            empty,
            also_empty,
        ];
        let rows = rows_text(&memory_rows(&machine, &Snapshot::default()));
        assert_eq!(
            rows[rows.len() - 2..],
            [
                "Modules|2 \u{d7} 8 GB, Contoso Memory CT8G",
                "|2 empty slots"
            ]
        );
        assert_eq!(rows[0], "Installed|16 GB in 2 modules");
    }

    #[test]
    fn memory_rows_show_an_empty_slot_and_missing_details() {
        let mut machine = info();
        let mut empty = module("DIMM B1", 0);
        empty.populated = false;
        empty.size_mb = None;
        let mut bare = module("DIMM A1", 4096);
        bare.manufacturer = None;
        bare.part_number = None;
        bare.configured_mts = None;
        bare.rated_mts = None;
        bare.kind = None;
        bare.form = None;
        machine.hardware.memory = vec![bare, empty];
        assert_eq!(
            rows_text(&memory_rows(&machine, &Snapshot::default())),
            [
                "Installed|4 GB in 1 module",
                "Modules|DIMM A1: 4 GB",
                "|DIMM B1: empty",
            ]
        );
    }

    #[test]
    fn memory_use_is_shown_even_without_firmware_details() {
        let snapshot = Snapshot {
            memory: MemoryUse::from_bytes(16 << 30, 8 << 30),
            ..Snapshot::default()
        };
        assert_eq!(
            rows_text(&memory_rows(&info(), &snapshot)),
            ["In use|8.0 GB of 16.0 GB (50%)"]
        );
    }

    #[test]
    fn speed_falls_back_to_the_rating_when_no_configured_speed_is_known() {
        let mut machine = info();
        let mut only_rated = module("DIMM A1", 8192);
        only_rated.configured_mts = None;
        machine.hardware.memory = vec![only_rated];
        let rows = memory_rows(&machine, &Snapshot::default());
        assert!(rows.iter().any(|r| r.value == "5600 MT/s (rated)"));
    }

    #[test]
    fn mainboard_rows_list_only_what_the_firmware_filled_in() {
        let mut machine = info();
        machine.hardware.board = Board {
            manufacturer: Some("Contoso".into()),
            model: Some("Board 7".into()),
            bios_vendor: Some("Contoso Firmware".into()),
            bios_date: Some("01/02/2026".into()),
            ..Board::default()
        };
        assert_eq!(
            rows_text(&mainboard_rows(&machine)),
            [
                "Maker|Contoso",
                "Model|Board 7",
                "BIOS vendor|Contoso Firmware",
                "BIOS date|01/02/2026",
            ]
        );
    }

    #[test]
    fn sections_come_in_a_fixed_order_and_skip_empty_ones() {
        let mut machine = info();
        machine.hardware.board.manufacturer = Some("Contoso".into());
        machine.hardware.processor.vendor = Some("GenuineContoso".into());
        let sections = detail_sections(&machine, &Snapshot::default());
        let headings: Vec<_> = sections.iter().map(|section| section.heading).collect();
        assert_eq!(headings, ["Processor", "Mainboard and BIOS"]);
        let live: Vec<_> = sections.iter().map(|section| section.live).collect();
        assert_eq!(live, [true, false], "only the processor shows live values");
    }

    #[test]
    fn sizes_use_the_largest_exact_unit() {
        assert_eq!(format_size_mb(512), "512 MB");
        assert_eq!(format_size_mb(8192), "8 GB");
        assert_eq!(format_size_mb(1536), "1.5 GB");
        assert_eq!(format_cache_size(48 * 1024), "48 KB");
        assert_eq!(format_cache_size(2 * 1024 * 1024), "2 MB");
        assert_eq!(format_cache_size(1536 * 1024), "1536 KB");
    }
}
