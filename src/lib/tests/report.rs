use super::*;
use crate::device::DeviceInfo;
use crate::hardware::{Board, Hardware, Processor};
use crate::model::{Arch, Fan, Temperature};
use crate::topology::CoreGroup;

fn format_rpm(rpm: Option<u32>) -> String {
    super::format_rpm(rpm, &NumberFormat::invariant())
}

fn system_rows(info: &SystemInfo) -> Vec<Row> {
    super::system_rows(info, &NumberFormat::invariant())
}

fn detail_sections(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Section> {
    super::detail_sections(info, snapshot, &NumberFormat::invariant())
}

fn processor_rows(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Row> {
    super::processor_rows(info, snapshot, &NumberFormat::invariant())
}

fn memory_rows(info: &SystemInfo, snapshot: &Snapshot) -> Vec<Row> {
    super::memory_rows(info, snapshot, &NumberFormat::invariant())
}

fn format_size_mb(mb: u32) -> String {
    super::format_size_mb(mb, &NumberFormat::invariant())
}

fn format_cache_size(bytes: u32) -> String {
    super::format_cache_size(bytes, &NumberFormat::invariant())
}

fn info() -> SystemInfo {
    SystemInfo {
        device: DeviceInfo::from_firmware(Some("Contoso"), Some("Laptop 7"), None),
        cpu_name: "Test CPU".into(),
        logical_processors: 8,
        gpus: vec!["Test GPU".into()],
        npus: vec!["Test NPU".into()],
        gpu_details: Vec::new(),
        npu_details: Vec::new(),
        network_hardware: crate::model::NetworkHardware {
            network: crate::model::AdapterInventory {
                availability: crate::model::InventoryAvailability::NotDetected,
                ..Default::default()
            },
            bluetooth: crate::model::AdapterInventory {
                availability: crate::model::InventoryAvailability::NotDetected,
                ..Default::default()
            },
        },
        optical_drives: crate::model::OpticalDriveInventory::default(),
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

// Positive tests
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
    assert!(
        rows.iter()
            .filter(|row| ["Device", "CPU", "GPU", "NPU"].contains(&row.label))
            .all(|row| !row.missing)
    );
}

// Negative tests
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

// Positive tests
#[test]
fn network_rows_keep_wifi_visible_when_ethernet_is_present() {
    let mut machine = info();
    machine.network_hardware.network = crate::model::AdapterInventory {
        adapters: vec![
            crate::model::HardwareAdapter {
                kind: crate::model::AdapterKind::Ethernet,
                name: "Dock Ethernet".into(),
                description: None,
                manufacturer: Some("Ethernet maker".into()),
                bus: Some("PCI".into()),
            },
            crate::model::HardwareAdapter {
                kind: crate::model::AdapterKind::Ethernet,
                name: "Second Ethernet".into(),
                description: None,
                manufacturer: None,
                bus: Some("USB".into()),
            },
            crate::model::HardwareAdapter {
                kind: crate::model::AdapterKind::Wifi,
                name: "Idle Wi-Fi".into(),
                description: None,
                manufacturer: Some("Wireless maker".into()),
                bus: Some("PCI".into()),
            },
        ],
        availability: crate::model::InventoryAvailability::Available,
    };
    machine.network_hardware.bluetooth = crate::model::AdapterInventory {
        adapters: vec![crate::model::HardwareAdapter {
            kind: crate::model::AdapterKind::Bluetooth,
            name: "Fixture Bluetooth radio".into(),
            description: None,
            manufacturer: None,
            bus: Some("USB".into()),
        }],
        availability: crate::model::InventoryAvailability::Available,
    };

    let network = super::network_rows(&machine);
    let bluetooth = super::bluetooth_rows(&machine);
    let system = system_rows(&machine);
    assert_eq!(
        values(&network, "Ethernet"),
        ["Dock Ethernet", "Second Ethernet"]
    );
    assert_eq!(values(&network, "Wi-Fi"), ["Idle Wi-Fi"]);
    assert_eq!(values(&bluetooth, "Bluetooth"), ["Fixture Bluetooth radio"]);
    assert_eq!(
        values(&network, ""),
        ["Ethernet 1", "Ethernet 2", "Wi-Fi 1"]
    );
    assert_eq!(values(&bluetooth, ""), ["Bluetooth 1"]);
    assert_eq!(
        values(&network, "Manufacturer"),
        ["Ethernet maker", "unavailable", "Wireless maker"]
    );
    assert_eq!(values(&network, "Bus"), ["PCI", "USB", "PCI"]);
    assert_eq!(values(&bluetooth, "Manufacturer"), ["unavailable"]);
    assert_eq!(values(&bluetooth, "Bus"), ["USB"]);
    assert!(
        network
            .iter()
            .any(|row| row.label == "Ethernet" && row.value == "Second Ethernet")
    );
    assert!(
        !system
            .iter()
            .any(|row| { ["Ethernet", "Wi-Fi", "Bluetooth"].contains(&row.label) })
    );
}

// Positive tests
#[test]
fn optical_drive_rows_keep_each_drive_and_its_properties_together() {
    let mut machine = info();
    machine.optical_drives = crate::model::OpticalDriveInventory {
        availability: crate::model::InventoryAvailability::Available,
        drives: vec![
            crate::model::OpticalDrive {
                kind: crate::model::OpticalDriveKind::Dvd,
                name: "USB DVD".into(),
                description: None,
                manufacturer: Some("Maker A".into()),
                bus: Some("USB".into()),
            },
            crate::model::OpticalDrive {
                kind: crate::model::OpticalDriveKind::BluRay,
                name: "Internal Blu-ray".into(),
                description: Some("Optical model".into()),
                manufacturer: None,
                bus: Some("SATA".into()),
            },
        ],
    };

    assert_eq!(
        rows_text(&super::optical_drive_rows(&machine)),
        [
            "|Optical drive 1",
            "Optical drive|USB DVD",
            "Type|DVD drive",
            "Manufacturer|Maker A",
            "Bus|USB",
            "|Optical drive 2",
            "Optical drive|Internal Blu-ray",
            "Type|Blu-ray drive",
            "Description|Optical model",
            "Manufacturer|unavailable",
            "Bus|SATA",
        ]
    );
}

// Negative tests
#[test]
fn adapter_rows_distinguish_unavailable_inventory_from_not_detected_hardware() {
    let mut machine = info();
    machine.network_hardware.network.availability =
        crate::model::InventoryAvailability::Unavailable;
    machine.network_hardware.bluetooth.availability =
        crate::model::InventoryAvailability::Unavailable;
    let network = super::network_rows(&machine);
    let bluetooth = super::bluetooth_rows(&machine);
    assert_eq!(values(&network, "Ethernet"), ["unavailable"]);
    assert_eq!(values(&network, "Wi-Fi"), ["unavailable"]);
    assert_eq!(values(&bluetooth, "Bluetooth"), ["unavailable"]);

    let mut machine = info();
    machine.network_hardware.network.availability =
        crate::model::InventoryAvailability::NotDetected;
    machine.network_hardware.bluetooth.availability =
        crate::model::InventoryAvailability::NotDetected;
    let network = super::network_rows(&machine);
    let bluetooth = super::bluetooth_rows(&machine);
    assert_eq!(values(&network, "Ethernet"), ["not detected"]);
    assert_eq!(values(&network, "Wi-Fi"), ["not detected"]);
    assert_eq!(values(&bluetooth, "Bluetooth"), ["not detected"]);

    machine.network_hardware.network = crate::model::AdapterInventory {
        adapters: vec![crate::model::HardwareAdapter {
            kind: crate::model::AdapterKind::OtherNetwork,
            name: "Unclassified physical adapter".into(),
            description: None,
            manufacturer: None,
            bus: Some("PCI".into()),
        }],
        availability: crate::model::InventoryAvailability::Partial,
    };
    let network = super::network_rows(&machine);
    assert_eq!(values(&network, "Ethernet"), ["unavailable"]);
    assert_eq!(values(&network, "Wi-Fi"), ["unavailable"]);
    assert_eq!(
        values(&network, "Network adapter"),
        ["Unclassified physical adapter"]
    );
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
fn accelerator_rows_separate_adapters_and_missing_details() {
    let mut machine = info();
    machine.gpus = vec!["GPU A".into(), "GPU B".into()];
    machine.gpu_details = vec![
        crate::model::AcceleratorInfo {
            name: "GPU A".into(),
            description: Some("Adapter model".into()),
            manufacturer: Some("Contoso".into()),
            driver_provider: Some("Driver maker".into()),
            driver_version: Some("31.0.1".into()),
        },
        crate::model::AcceleratorInfo {
            name: "GPU B".into(),
            ..Default::default()
        },
    ];
    let rows = gpu_rows(&machine);
    assert_eq!((rows[0].label, rows[0].value.as_str()), ("", "GPU 1"));
    assert_eq!(
        (rows[1].label, rows[1].value.as_str()),
        ("Adapter", "GPU A")
    );
    assert_eq!(
        (rows[2].label, rows[2].value.as_str()),
        ("Description", "Adapter model")
    );
    assert_eq!(
        (rows[3].label, rows[3].value.as_str()),
        ("Manufacturer", "Contoso")
    );
    assert_eq!(
        (rows[4].label, rows[4].value.as_str()),
        ("Driver provider", "Driver maker")
    );
    assert_eq!(
        (rows[5].label, rows[5].value.as_str()),
        ("Driver version", "31.0.1")
    );
    assert_eq!((rows[6].label, rows[6].value.as_str()), ("", "GPU 2"));
    assert_eq!(
        (rows[7].label, rows[7].value.as_str()),
        ("Adapter", "GPU B")
    );
    assert_eq!(
        (rows[8].label, rows[8].value.as_str()),
        ("Driver version", "unavailable")
    );
    assert!(rows[8].missing);

    machine.gpus.clear();
    machine.gpu_details.clear();
    let missing = gpu_rows(&machine);
    assert_eq!(missing[0].value, NOT_DETECTED);
    assert!(missing[0].missing);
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
fn missing_accelerators_do_not_create_detail_sections() {
    let mut machine = info();
    machine.gpus.clear();
    machine.npus.clear();
    machine.gpu_details.clear();
    machine.npu_details.clear();
    machine.hardware = Hardware::default();
    let sections = detail_sections(&machine, &Snapshot::default());
    assert_eq!(
        sections
            .iter()
            .map(|section| section.heading)
            .collect::<Vec<_>>(),
        [CPU_HEADING, "Network", "Bluetooth"]
    );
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
            "|Memory module 1",
            "Module|DIMM A1: 8 GB, Contoso Memory CT8G",
            "|Memory module 2",
            "Module|DIMM B1: 4 GB, Contoso Memory CT8G",
        ]
    );
}

#[test]
fn identical_memory_modules_remain_distinguishable_without_inventing_names() {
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
        rows[rows.len() - 4..],
        [
            "|Memory module 3",
            "Module|DIMM C1: empty",
            "|Memory module 4",
            "Module|DIMM D1: empty"
        ]
    );
    assert_eq!(rows[0], "Installed|16 GB in 2 modules");
    assert_eq!(
        rows[3..7],
        [
            "|Memory module 1",
            "Module|DIMM A1: 8 GB, Contoso Memory CT8G",
            "|Memory module 2",
            "Module|DIMM B1: 8 GB, Contoso Memory CT8G"
        ]
    );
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
            "|Memory module 1",
            "Module|DIMM A1: 4 GB",
            "|Memory module 2",
            "Module|DIMM B1: empty",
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
fn unknown_module_size_does_not_become_an_installed_capacity() {
    let mut machine = info();
    let mut unknown = module("DIMM B1", 8192);
    unknown.size_mb = None;
    let mut known = module("DIMM A1", 8192);
    known.configured_mts = known.rated_mts;
    machine.hardware.memory = vec![known, unknown];
    assert_eq!(
        rows_text(&memory_rows(&machine, &Snapshot::default())),
        [
            "Installed|2 modules",
            "Type|DDR5, SO-DIMM",
            "Speed|5600 MT/s",
            "|Memory module 1",
            "Module|DIMM A1: 8 GB, Contoso Memory CT8G",
            "|Memory module 2",
            "Module|DIMM B1: size not reported, Contoso Memory CT8G",
        ]
    );
}

#[test]
fn cache_rows_label_known_levels_and_omit_unknown_levels() {
    let mut machine = info();
    machine.hardware.processor.topology.caches = vec![
        cache(1, CacheKind::Unified, 64, 1),
        cache(4, CacheKind::Unified, 64 * 1024, 1),
        cache(5, CacheKind::Unified, 128 * 1024, 1),
    ];
    assert_eq!(
        rows_text(&processor_rows(&machine, &Snapshot::default())),
        ["L1 cache|64 KB", "L4 cache|64 MB"]
    );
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
    assert_eq!(
        headings,
        [
            CPU_HEADING,
            GPU_HEADING,
            NPU_HEADING,
            "Mainboard and BIOS",
            "Network",
            "Bluetooth"
        ]
    );
    let live: Vec<_> = sections.iter().map(|section| section.live).collect();
    assert_eq!(
        live,
        [true, true, true, false, false, false],
        "only processor and accelerator sections show live values"
    );
}

#[test]
fn accelerator_monitor_shows_only_firmware_named_zones_without_assigning_devices() {
    let snapshot = Snapshot {
        temperatures: vec![
            grouped("a", "GFXZ", Some(42.0), Group::Gpu),
            grouped("b", "NPUZ", None, Group::Npu),
            grouped("c", "TZ01", Some(70.0), Group::System),
        ],
        ..Snapshot::default()
    };
    let gpu = accelerator_monitor_rows(&snapshot, Group::Gpu, |t| {
        t.map_or_else(|| "n/a".to_string(), |v| format!("{v:.1} C"))
    });
    assert_eq!(
        values(&gpu, "Firmware zone"),
        ["GFXZ: 42.0 C (not per-device)"]
    );
    assert!(
        gpu.iter()
            .any(|row| row.label == "Fan speed" && row.missing && row.value == "not attributed")
    );
    for label in ["Clock", "Utilization", "Memory", "Power"] {
        assert_eq!(values(&gpu, label), ["not collected"]);
    }
    let npu = accelerator_monitor_rows(&snapshot, Group::Npu, |_| "n/a".into());
    assert_eq!(
        values(&npu, "Firmware zone"),
        ["NPUZ: n/a (not per-device)"]
    );
    assert!(
        npu.iter()
            .find(|row| row.label == "Firmware zone")
            .unwrap()
            .missing
    );
    let empty = accelerator_monitor_rows(&Snapshot::default(), Group::Gpu, |_| unreachable!());
    assert_eq!(values(&empty, "Firmware zone"), ["not found"]);
}

#[test]
fn accelerator_details_keep_unavailable_sensor_values_visible() {
    let snapshot = Snapshot {
        temperatures: vec![grouped("fixture", "GPUZ", None, Group::Gpu)],
        ..Snapshot::default()
    };
    let sections = detail_sections(&info(), &snapshot);
    let gpu = sections
        .iter()
        .find(|section| section.heading == GPU_HEADING)
        .unwrap();
    assert!(gpu.rows.iter().any(|row| {
        row.label == "Firmware zone" && row.missing && row.value == "GPUZ: n/a (not per-device)"
    }));
}

#[test]
fn detailed_adapters_without_legacy_names_still_show_their_own_zones() {
    let mut machine = info();
    machine.gpus.clear();
    machine.npus.clear();
    machine.gpu_details.push(crate::model::AcceleratorInfo {
        name: "Fixture GPU".into(),
        description: Some("fixture gpu".into()),
        ..Default::default()
    });
    machine.npu_details.push(crate::model::AcceleratorInfo {
        name: "Fixture accelerator".into(),
        ..Default::default()
    });
    let snapshot = Snapshot {
        temperatures: vec![
            grouped("gpu", "GPUZ", Some(42.0), Group::Gpu),
            grouped("npu", "NPUZ", Some(38.0), Group::Npu),
        ],
        ..Snapshot::default()
    };
    let sections = detail_sections(&machine, &snapshot);
    for (heading, label, name, zone) in [
        (
            GPU_HEADING,
            "Adapter",
            "Fixture GPU",
            "GPUZ: 42.0 \u{b0}C (not per-device)",
        ),
        (
            NPU_HEADING,
            "Accelerator",
            "Fixture accelerator",
            "NPUZ: 38.0 \u{b0}C (not per-device)",
        ),
    ] {
        let rows = &sections
            .iter()
            .find(|section| section.heading == heading)
            .unwrap()
            .rows;
        assert_eq!(values(rows, label), [name]);
        assert_eq!(values(rows, "Firmware zone"), [zone]);
        assert!(!rows.iter().any(|row| row.value.starts_with("Description:")));
    }
}

#[test]
fn identical_empty_memory_slots_are_counted_without_inventing_capacity() {
    let mut machine = info();
    machine.hardware.memory = ["DIMM A1", "DIMM B1"]
        .map(|slot| MemoryModule {
            locator: Some(slot.into()),
            ..Default::default()
        })
        .into();
    let rows = memory_rows(&machine, &Snapshot::default());
    assert_eq!(
        values(&rows, "Module"),
        ["DIMM A1: empty", "DIMM B1: empty"]
    );
    assert_eq!(values(&rows, ""), ["Memory module 1", "Memory module 2"]);
    assert!(values(&rows, "Installed").is_empty());
}

// Negative tests
#[test]
fn battery_rows_do_not_invent_missing_charge_or_an_inapplicable_estimate() {
    let battery = crate::model::Battery {
        label: "Internal pack".into(),
        charge_percent: None,
        remaining_mwh: None,
        design_mwh: None,
        full_mwh: None,
        cycle_count: None,
        retention_percent: None,
        power_state: BatteryPowerState::Unknown,
        rate_mw: None,
        temperature_tenth_kelvin: None,
        estimated_minutes: Some(5),
    };
    let snapshot = Snapshot {
        batteries: vec![battery],
        ..Snapshot::default()
    };
    let rows = battery_rows(&snapshot, &NumberFormat::invariant());
    assert!(
        rows.iter()
            .any(|row| row.missing && row.value == "Charge unavailable")
    );
    assert!(rows.iter().any(|row| row.value == "unavailable"));
    assert!(!rows.iter().any(|row| row.value.contains("5 min")));
    assert_eq!(
        estimate_time_text(
            BatteryPowerState::Charging,
            None,
            &NumberFormat::invariant()
        ),
        "unavailable"
    );
}

// Positive tests
#[test]
fn battery_report_groups_fields_without_conflating_zero_and_missing_values() {
    let snapshot = Snapshot {
        battery_availability: BatteryAvailability::Partial,
        batteries: vec![
            crate::model::Battery {
                label: "Battery 1".into(),
                charge_percent: Some(0),
                remaining_mwh: Some(0),
                design_mwh: Some(0),
                full_mwh: Some(0),
                cycle_count: Some(0),
                retention_percent: Some(0),
                power_state: BatteryPowerState::Unknown,
                rate_mw: Some(0),
                temperature_tenth_kelvin: None,
                estimated_minutes: None,
            },
            crate::model::Battery {
                label: "External pack".into(),
                charge_percent: None,
                remaining_mwh: None,
                design_mwh: None,
                full_mwh: None,
                cycle_count: None,
                retention_percent: None,
                power_state: BatteryPowerState::Unknown,
                rate_mw: None,
                temperature_tenth_kelvin: None,
                estimated_minutes: None,
            },
        ],
        ..Snapshot::default()
    };
    let numbers = NumberFormat::invariant();
    let report = battery_report(&snapshot, &numbers);

    assert_eq!(
        report
            .batteries
            .iter()
            .map(|battery| battery.heading.value.as_str())
            .collect::<Vec<_>>(),
        ["Battery 1", "Battery 2: External pack"]
    );
    assert_eq!(
        report.batteries[0]
            .fields()
            .iter()
            .map(|reading| reading.field)
            .collect::<Vec<_>>(),
        BatteryField::ALL
    );
    assert_eq!(
        report.batteries[0].field(BatteryField::Charge).value,
        "0% charge"
    );
    assert!(!report.batteries[0].field(BatteryField::Charge).missing);
    assert!(report.batteries[1].field(BatteryField::Charge).missing);
    assert_eq!(
        report.iter_rows().cloned().collect::<Vec<_>>(),
        battery_rows(&snapshot, &numbers)
    );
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
