use super::*;
use hardware_info::device::DeviceInfo;
use hardware_info::hardware::{Board, Hardware, Processor};
use hardware_info::model::{
    Arch, Battery, BatteryAvailability, BatteryPowerState, Fan, Group, MemoryUse, PowerSource,
    Temperature,
};
use hardware_info::smbios::MemoryModule;
use hardware_info::topology::{CacheGroup, CacheKind, CoreGroup, Topology};

fn render_text(info: &SystemInfo, snapshot: &Snapshot, version: &str) -> String {
    super::render_text(info, snapshot, version, &NumberFormat::invariant())
}

fn format_celsius(value: Option<f64>) -> String {
    super::format_celsius(value, &NumberFormat::invariant())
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
        network_hardware: hardware_info::model::NetworkHardware::default(),
        optical_drives: hardware_info::model::OpticalDriveInventory::default(),
        build_arch: Arch::X64,
        native_arch: Arch::X64,
        hardware: Hardware::default(),
    }
}

fn detailed_info() -> SystemInfo {
    let mut machine = info();
    machine.hardware = Hardware {
        processor: Processor {
            vendor: Some("GenuineContoso".into()),
            base_mhz: Some(1700),
            topology: Topology {
                core_groups: vec![
                    CoreGroup {
                        efficiency_class: 1,
                        cores: 2,
                        threads: 4,
                    },
                    CoreGroup {
                        efficiency_class: 0,
                        cores: 4,
                        threads: 4,
                    },
                ],
                caches: vec![CacheGroup {
                    level: 3,
                    kind: CacheKind::Unified,
                    size_bytes: 12 << 20,
                    count: 1,
                }],
            },
            instruction_sets: vec!["AVX", "AVX2"],
            ..Processor::default()
        },
        memory: vec![MemoryModule {
            locator: Some("DIMM \"A1\"".into()),
            populated: true,
            size_mb: Some(8192),
            kind: Some("DDR5"),
            form: None,
            rated_mts: Some(5600),
            configured_mts: None,
            manufacturer: None,
            part_number: None,
        }],
        board: Board {
            manufacturer: Some("Contoso".into()),
            ..Board::default()
        },
    };
    machine
}

fn grouped(id: &str, label: &str, celsius: Option<f64>, group: Group) -> Temperature {
    Temperature {
        id: id.into(),
        label: label.into(),
        celsius,
        group,
    }
}

fn temp(id: &str, label: &str, celsius: Option<f64>) -> Temperature {
    grouped(id, label, celsius, Group::System)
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
fn battery_inventory_state_is_visible_in_text_and_json() {
    let snapshot = Snapshot {
        battery_availability: BatteryAvailability::NoBattery,
        ..Snapshot::default()
    };
    assert!(render_text(&info(), &snapshot, "test").contains("No battery detected"));
    assert!(
        render_json(&info(), &snapshot, "test").contains("\"batteryAvailability\":\"noBattery\"")
    );
}

#[test]
fn system_power_source_is_visible_without_charger_wattage() {
    let snapshot = Snapshot {
        power_source: Some(PowerSource::Ac),
        battery_availability: BatteryAvailability::NoBattery,
        ..Snapshot::default()
    };
    let text = render_text(&info(), &snapshot, "test");
    assert!(text.contains("Power source:"));
    assert!(text.contains("AC power"));
    assert!(text.contains("Wattage unavailable"));

    let json = render_json(&info(), &snapshot, "test");
    assert!(json.contains("\"powerSource\":\"ac\""));
    assert!(json.contains("\"chargerWatts\":null"));
}

#[test]
fn battery_details_have_separate_labels_and_values_in_text() {
    let snapshot = Snapshot {
        battery_availability: BatteryAvailability::Available,
        batteries: vec![Battery {
            label: "Battery 1".into(),
            charge_percent: Some(50),
            remaining_mwh: Some(20_000),
            design_mwh: Some(50_000),
            full_mwh: None,
            cycle_count: Some(10),
            retention_percent: None,
            power_state: BatteryPowerState::Unknown,
            rate_mw: None,
            temperature_tenth_kelvin: None,
            estimated_minutes: None,
        }],
        ..Snapshot::default()
    };
    let text = render_text(&info(), &snapshot, "test");
    for (label, value) in [
        ("Design:", "50000 mWh"),
        ("Full charge:", "unavailable"),
        ("Cycles:", "10"),
    ] {
        assert!(
            text.lines()
                .any(|line| line.trim_start().starts_with(label) && line.ends_with(value))
        );
    }
}

#[test]
fn text_uses_regional_separators_but_json_keeps_numeric_values() {
    let snapshot = Snapshot {
        cpu_mhz: Some(2400),
        battery_availability: BatteryAvailability::Available,
        batteries: vec![Battery {
            label: "Battery 1".into(),
            charge_percent: Some(50),
            remaining_mwh: Some(20_000),
            design_mwh: Some(50_000),
            full_mwh: Some(40_000),
            cycle_count: Some(1200),
            retention_percent: Some(80),
            power_state: BatteryPowerState::Discharging,
            rate_mw: Some(-1470),
            temperature_tenth_kelvin: None,
            estimated_minutes: Some(1200),
        }],
        ..Snapshot::default()
    };
    let de = NumberFormat::new(".", ",", "3;0").unwrap();
    let text = super::render_text(&info(), &snapshot, "test", &de);
    assert!(text.contains("50.000 mWh"));
    assert!(text.contains("2.400 MHz"));
    assert!(text.contains("-1,47 W battery rate"));
    let json = render_json(&info(), &snapshot, "test");
    assert!(json.contains("\"designMwh\":50000"));
    assert!(json.contains("\"rateMw\":-1470"));
    assert!(!json.contains("50.000"));
}

// Negative tests
#[test]
fn unavailable_battery_inventory_is_not_reported_as_empty() {
    let snapshot = Snapshot::default();
    assert!(render_text(&info(), &snapshot, "test").contains("Battery information unavailable"));
    assert!(
        render_json(&info(), &snapshot, "test").contains("\"batteryAvailability\":\"unavailable\"")
    );
}

// Positive tests
#[test]
fn formats_celsius_and_missing_readings() {
    assert_eq!(format_celsius(Some(54.7)), "54.7 \u{b0}C");
    assert_eq!(format_celsius(None), "n/a");
}

#[test]
fn text_report_lists_sensors_and_the_hottest_zone() {
    let snapshot = Snapshot {
        temperatures: vec![
            temp("a", "THRM", None),
            temp("b", "TZ01", Some(41.0)),
            temp("c", "TZ02", Some(57.2)),
        ],
        ..Snapshot::default()
    };
    let text = render_text(&info(), &snapshot, "9.9.9");
    assert!(text.contains("Hardware Info 9.9.9"));
    assert!(text.contains("Device:        Contoso Laptop 7"));
    assert!(text.contains("CPU:           Test CPU"));
    assert!(text.contains("GPU:           Test GPU"));
    assert!(text.contains("NPU:           Test NPU"));
    assert!(text.contains("TZ01"));
    assert!(text.contains("n/a"));
    assert!(text.contains("Hottest: 57.2 \u{b0}C (TZ02)"));
    assert!(text.contains("No fan speed is available"));
}

#[test]
fn text_report_groups_sensors_and_leaves_out_empty_groups() {
    let text = render_text(&info(), &grouped_snapshot(), "1.0.0");
    let order: Vec<usize> = ["  System\n", "TZ01", "  CPU\n", "CPUZ"]
        .iter()
        .map(|needle| text.find(needle).unwrap_or_else(|| panic!("{needle}")))
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    assert!(!text.contains("  GPU\n"), "{text}");
    assert!(!text.contains("  NPU\n"), "{text}");
    assert!(!text.contains("no sensor identified"), "{text}");
    assert!(text.contains("Windows does not say which component"));
}

#[test]
fn reports_fan_guidance_once_in_text_and_alongside_other_json_warnings() {
    let snapshot = Snapshot {
        fan_note: Some("Administrator may help."),
        warnings: vec!["Thermal zones unavailable.".into()],
        ..Snapshot::default()
    };
    let text = render_text(&info(), &snapshot, "1.0.0");
    assert!(text.contains("Fans\n  Administrator may help.\n"));
    assert_eq!(text.matches("Administrator may help.").count(), 1);
    let json = render_json(&info(), &snapshot, "1.0.0");
    assert!(
        json.contains(r#""warnings":["Thermal zones unavailable.","Administrator may help."]"#)
    );
}

#[test]
fn json_escapes_special_characters() {
    assert_eq!(json_string("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
}

// Negative tests
#[test]
fn json_report_uses_null_for_missing_values() {
    let snapshot = Snapshot {
        temperatures: vec![temp("\\_SB.TZ01", "TZ01", None)],
        fans: vec![Fan {
            label: "ACPI fan 1".into(),
            rpm: None,
        }],
        warnings: vec!["w".into()],
        ..Snapshot::default()
    };
    let json = render_json(&info(), &snapshot, "1.0.0");
    assert!(json.contains("\"id\":\"\\\\_SB.TZ01\""));
    assert!(json.contains("\"group\":\"system\""));
    assert!(json.contains("\"celsius\":null"));
    assert!(json.contains("\"rpm\":null"));
    assert!(json.contains("\"warnings\":[\"w\"]"));
    assert!(json.starts_with('{') && json.ends_with('}'));
}

#[test]
fn json_report_describes_the_device_and_accelerators() {
    let mut machine = info();
    machine.gpu_details = vec![hardware_info::model::AcceleratorInfo {
        name: "Test GPU".into(),
        description: Some("Graphics model".into()),
        manufacturer: Some("Contoso".into()),
        driver_provider: Some("Contoso drivers".into()),
        driver_version: Some("31.0.1".into()),
    }];
    machine.npu_details = vec![hardware_info::model::AcceleratorInfo {
        name: "Test NPU".into(),
        ..Default::default()
    }];
    machine.network_hardware.network = hardware_info::model::AdapterInventory {
        adapters: vec![hardware_info::model::HardwareAdapter {
            kind: hardware_info::model::AdapterKind::Ethernet,
            name: "Fixture Ethernet".into(),
            description: None,
            manufacturer: Some("Fixture maker".into()),
            bus: Some("PCI".into()),
        }],
        availability: hardware_info::model::InventoryAvailability::Available,
    };
    machine.network_hardware.bluetooth.availability =
        hardware_info::model::InventoryAvailability::NotDetected;
    let json = render_json(&machine, &Snapshot::default(), "1.0.0");
    assert!(json.contains(
        "\"device\":{\"manufacturer\":\"Contoso\",\"model\":\"Laptop 7\",\"family\":null,\"placeholder\":false}"
    ));
    assert!(json.contains("\"gpus\":[\"Test GPU\"]"));
    assert!(json.contains("\"npus\":[\"Test NPU\"]"));
    assert!(json.contains("\"gpuDetails\":[{\"name\":\"Test GPU\",\"description\":\"Graphics model\",\"manufacturer\":\"Contoso\",\"driverProvider\":\"Contoso drivers\",\"driverVersion\":\"31.0.1\"}]"));
    assert!(json.contains(
        "\"npuDetails\":[{\"name\":\"Test NPU\",\"description\":null,\"manufacturer\":null,\"driverProvider\":null,\"driverVersion\":null}]"
    ));
    assert!(json.contains(
        "\"networkHardware\":{\"network\":{\"availability\":\"available\",\"adapters\":[{\"kind\":\"ethernet\",\"name\":\"Fixture Ethernet\",\"description\":null,\"manufacturer\":\"Fixture maker\",\"bus\":\"PCI\"}]},\"bluetooth\":{\"availability\":\"notDetected\",\"adapters\":[]}}"
    ));

    let mut bare = info();
    bare.device = DeviceInfo::default();
    bare.gpus.clear();
    bare.npus.clear();
    let json = render_json(&bare, &Snapshot::default(), "1.0.0");
    assert!(json.contains("\"manufacturer\":null,\"model\":null"));
    assert!(json.contains("\"gpus\":[],\"npus\":[]"));
}

#[test]
fn text_report_lists_the_detail_sections_after_the_fans() {
    let snapshot = Snapshot {
        cpu_mhz: Some(2400),
        memory: MemoryUse::from_bytes(16 << 30, 8 << 30),
        ..Snapshot::default()
    };
    let text = render_text(&detailed_info(), &snapshot, "1.0.0");
    let order: Vec<usize> = [
        "\nFans\n",
        "\nCentral Processing Unit (CPU)\n",
        "\nGraphics Processing Unit (GPU)\n",
        "\nNeural Processing Unit (NPU)\n",
        "\nMemory\n",
        "\nMainboard and BIOS\n",
        "\nNetwork\n",
        "\nBluetooth\n",
    ]
    .iter()
    .map(|needle| {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {text}"))
    })
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    assert!(
        text.contains("  Vendor:            GenuineContoso\n"),
        "{text}"
    );
    assert!(text.contains("(2 performance, 4 efficiency)"), "{text}");
    assert!(text.contains("Current clock:     2400 MHz"), "{text}");
    assert!(text.contains("L3 cache:          12 MB"), "{text}");
    assert!(
        text.contains("In use:     8.0 GB of 16.0 GB (50%)"),
        "{text}"
    );
}

#[test]
fn accelerator_sections_do_not_attribute_firmware_zones_or_fans_to_a_device() {
    let snapshot = Snapshot {
        temperatures: vec![
            Temperature {
                id: "GFXZ".into(),
                label: "GFXZ".into(),
                group: Group::Gpu,
                celsius: Some(50.0),
            },
            Temperature {
                id: "TZ01".into(),
                label: "TZ01".into(),
                group: Group::System,
                celsius: Some(42.0),
            },
        ],
        ..Snapshot::default()
    };
    let text = render_text(&info(), &snapshot, "1.0.0");
    let gpu = text
        .split("\nGraphics Processing Unit (GPU)\n")
        .nth(1)
        .unwrap()
        .split("\nNeural Processing Unit (NPU)\n")
        .next()
        .unwrap();
    assert!(gpu.contains("GFXZ: 50.0 \u{b0}C (not per-device)"));
    assert!(!gpu.contains("TZ01"));
    assert!(gpu.contains("not attributed"));
    assert!(gpu.contains("not collected"));
    assert!(text.contains("Compute accelerator; NPU not confirmed"));
}

#[test]
fn text_report_omits_sections_it_has_nothing_for() {
    let text = render_text(&info(), &Snapshot::default(), "1.0.0");
    assert!(text.contains("\nCentral Processing Unit (CPU)\n"));
    for heading in ["\nMemory\n", "\nMainboard and BIOS\n"] {
        assert!(!text.contains(heading), "{text}");
    }
}

#[test]
fn json_report_describes_the_processor_memory_and_mainboard() {
    let snapshot = Snapshot {
        cpu_mhz: Some(2400),
        memory: MemoryUse::from_bytes(16 << 30, 8 << 30),
        ..Snapshot::default()
    };
    let json = render_json(&detailed_info(), &snapshot, "1.0.0");
    assert!(json.contains("\"processor\":{\"vendor\":\"GenuineContoso\",\"identification\":null,\"cores\":6,\"threads\":8,"));
    assert!(json.contains("\"coreClasses\":[{\"efficiencyClass\":1,\"cores\":2,\"threads\":4},{\"efficiencyClass\":0,\"cores\":4,\"threads\":4}]"));
    assert!(
        json.contains("\"baseMhz\":1700,\"currentMhz\":2400,\"maxMhz\":null,\"externalMhz\":null")
    );
    assert!(json.contains(
        "\"caches\":[{\"level\":3,\"type\":\"unified\",\"sizeBytes\":12582912,\"count\":1}]"
    ));
    assert!(json.contains("\"instructionSets\":[\"AVX\",\"AVX2\"]"));
    assert!(json.contains("\"memory\":{\"usedMb\":8200,\"totalMb\":16400,\"modules\":[{\"locator\":\"DIMM \\\"A1\\\"\",\"populated\":true,\"sizeMb\":8192,\"type\":\"DDR5\",\"form\":null,\"ratedMts\":5600,\"configuredMts\":null,\"manufacturer\":null,\"partNumber\":null}]}"));
    assert!(json.contains("\"mainboard\":{\"manufacturer\":\"Contoso\",\"model\":null,"));
}

#[test]
fn json_report_uses_null_and_empty_lists_when_details_are_unknown() {
    let json = render_json(&info(), &Snapshot::default(), "1.0.0");
    assert!(json.contains("\"processor\":{\"vendor\":null,\"identification\":null,\"cores\":0,\"threads\":0,\"coreClasses\":[],"));
    assert!(json.contains("\"memory\":{\"usedMb\":null,\"totalMb\":null,\"modules\":[]}"));
    assert!(json.contains("\"mainboard\":{\"manufacturer\":null,"));
}
