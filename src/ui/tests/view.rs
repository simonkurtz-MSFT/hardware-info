use super::*;
use crate::dxcore::{
    Adapter as DxCoreAdapter, Engine as DxCoreEngine, HardwareType as DxCoreHardwareType,
    MemoryUsage as DxCoreMemoryUsage, PhysicalAdapter as DxCorePhysicalAdapter,
    Snapshot as DxCoreSnapshot,
};
use hardware_info::device::DeviceInfo;
use hardware_info::model::{Arch, Battery, BatteryAvailability, BatteryPowerState, Temperature};
use hardware_info::storage::{
    NvmeHealth, StorageAvailability, StorageBus, StorageDevice, StorageLocation, StorageSnapshot,
};

fn fixture_rows(info: &SystemInfo, snapshot: &Snapshot, unit: TemperatureUnit) -> DashboardRows {
    DashboardRows::new(info, snapshot, unit, NumberFormat::invariant())
}

fn battery(label: &str, estimated_minutes: Option<u32>) -> Battery {
    Battery {
        label: label.into(),
        charge_percent: None,
        remaining_mwh: None,
        design_mwh: None,
        full_mwh: None,
        cycle_count: None,
        retention_percent: None,
        power_state: if estimated_minutes.is_some() {
            BatteryPowerState::Charging
        } else {
            BatteryPowerState::Unknown
        },
        rate_mw: None,
        temperature_tenth_kelvin: None,
        estimated_minutes,
    }
}

fn battery_field_visible(rows: &DashboardRows, battery_name: &str, label: &str) -> bool {
    let start = rows
        .power
        .iter()
        .position(|row| row.label == "Battery" && row.value == battery_name)
        .unwrap();
    let end = rows
        .power
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, row)| row.label == "Battery")
        .map_or(rows.power.len(), |(index, _)| index);
    let index = (start + 1..end)
        .find(|index| rows.power[*index].label == label)
        .unwrap();
    rows.power_visible[index]
}

fn format_temperature(celsius: Option<f64>, unit: TemperatureUnit) -> String {
    super::format_temperature(celsius, unit, &NumberFormat::invariant())
}

fn fixture_system() -> SystemInfo {
    SystemInfo {
        device: DeviceInfo::default(),
        cpu_name: "Fixture processor".into(),
        logical_processors: 4,
        gpus: Vec::new(),
        npus: Vec::new(),
        gpu_details: Vec::new(),
        npu_details: Vec::new(),
        network_hardware: hardware_info::model::NetworkHardware::default(),
        optical_drives: hardware_info::model::OpticalDriveInventory::default(),
        build_arch: Arch::X64,
        native_arch: Arch::X64,
        hardware: Default::default(),
    }
}

// This opt-in benchmark uses only fixture data and the current process counters.
#[cfg(windows)]
#[test]
#[ignore = "manual synthetic storage refresh measurement"]
fn measure_synthetic_storage_refresh() {
    use std::hint::black_box;
    use std::time::Instant;

    fn measure(name: &str, iterations: u32, mut operation: impl FnMut()) {
        for _ in 0..100 {
            operation();
        }
        let (cpu_before, memory_before) =
            crate::process::measurement_counters().expect("process counters unavailable");
        let start = Instant::now();
        for _ in 0..iterations {
            operation();
        }
        let elapsed = start.elapsed();
        let (cpu_after, memory_after) =
            crate::process::measurement_counters().expect("process counters unavailable");
        eprintln!(
            "{name}: {iterations} iterations, wall {:.3} us/op, CPU {:.3} us/op, \
             private working set before {} bytes, after {} bytes",
            elapsed.as_secs_f64() * 1_000_000.0 / f64::from(iterations),
            (cpu_after - cpu_before) as f64 / 10.0 / f64::from(iterations),
            memory_before,
            memory_after,
        );
    }

    let info = fixture_system();
    let live = Snapshot::default();
    for count in [1, 4, 16] {
        let storage = StorageSnapshot {
            availability: StorageAvailability::Available,
            devices: (0..count)
                .map(|index| StorageDevice {
                    label: format!("Drive {}", index + 1),
                    model: Some("Synthetic NVMe drive".into()),
                    bus: Some(StorageBus::Nvme),
                    location: StorageLocation::Internal,
                    handle_opened: true,
                    capacity_bytes: Some(512 * 1024 * 1024 * 1024),
                    device_temperature_celsius: Some(48),
                    controller_temperature_celsius: Some(46),
                    nvme_health: Some(NvmeHealth {
                        critical_warning: 0,
                        temperature_celsius: Some(46),
                        available_spare_percent: Some(92),
                        available_spare_threshold_percent: Some(10),
                        percentage_used: 25,
                        media_errors: Some(0),
                        power_on_hours: Some(360),
                    }),
                })
                .collect(),
        };
        let mut rows = fixture_rows(&info, &live, TemperatureUnit::Celsius);
        measure(
            &format!("{count} drives, snapshot clone"),
            1_000_000,
            || {
                black_box(black_box(&storage).clone());
            },
        );
        measure(&format!("{count} drives, storage rows"), 50_000, || {
            rows.update_storage(black_box(&storage), TemperatureUnit::Celsius);
            black_box(&rows.storage);
        });
        measure(
            &format!("{count} drives, live and storage rows"),
            50_000,
            || {
                rows.update_live(&info, black_box(&live), TemperatureUnit::Celsius);
                rows.update_storage(black_box(&storage), TemperatureUnit::Celsius);
                black_box(&rows.storage);
            },
        );
        measure(&format!("{count} drives, initial rows"), 10_000, || {
            let mut rows = fixture_rows(&info, &live, TemperatureUnit::Celsius);
            rows.update_storage(black_box(&storage), TemperatureUnit::Celsius);
            black_box(rows);
        });
    }
}

// Positive tests
#[test]
fn dashboard_visibility_preserves_available_zeroes_and_restores_missing_rows() {
    let rows = [
        Row::missing("Temperature", "unavailable"),
        Row::found("Utilization", "0%"),
        Row::found("Fan", "0 RPM"),
        Row::missing("Power", "not collected"),
    ];
    let visible: Vec<_> = visible_rows(&rows, false, None)
        .map(|row| row.label)
        .collect();
    assert_eq!(visible, ["Utilization", "Fan"]);
    assert_eq!(
        visible_rows(&rows, true, None).collect::<Vec<_>>(),
        rows.iter().collect::<Vec<_>>()
    );
    assert!(reading_visible(true, false));
    assert!(reading_visible(false, true));
    assert!(!reading_visible(false, false));
}

#[test]
fn dashboard_network_and_bluetooth_cards_show_hardware_without_connection_details() {
    let mut info = fixture_system();
    info.network_hardware.network = hardware_info::model::AdapterInventory {
        adapters: vec![hardware_info::model::HardwareAdapter {
            kind: hardware_info::model::AdapterKind::Wifi,
            name: "Fixture Wi-Fi".into(),
            description: None,
            manufacturer: Some("Fixture maker".into()),
            bus: Some("PCI".into()),
        }],
        availability: hardware_info::model::InventoryAvailability::Available,
    };
    info.network_hardware.bluetooth = hardware_info::model::AdapterInventory {
        adapters: vec![hardware_info::model::HardwareAdapter {
            kind: hardware_info::model::AdapterKind::Bluetooth,
            name: "Fixture Bluetooth radio".into(),
            description: None,
            manufacturer: Some("Fixture maker".into()),
            bus: Some("USB".into()),
        }],
        availability: hardware_info::model::InventoryAvailability::Available,
    };
    let rows = fixture_rows(&info, &Snapshot::default(), TemperatureUnit::Celsius);
    assert!(
        rows.network
            .iter()
            .any(|row| row.label == "Wi-Fi" && row.value == "Fixture Wi-Fi")
    );
    assert!(
        rows.bluetooth
            .iter()
            .any(|row| row.label == "Bluetooth" && row.value == "Fixture Bluetooth radio")
    );
    assert!(
        rows.network
            .iter()
            .any(|row| row.label == "Manufacturer" && row.value == "Fixture maker")
    );
    assert!(
        rows.network
            .iter()
            .any(|row| row.label == "Bus" && row.value == "PCI")
    );
    assert!(
        rows.system
            .iter()
            .all(|row| !["Ethernet", "Wi-Fi", "Bluetooth"].contains(&row.label))
    );
    assert!(
        rows.network
            .iter()
            .chain(&rows.bluetooth)
            .all(|row| !row.value.contains("connected"))
    );
}

// Negative tests
#[test]
fn dashboard_visibility_omits_empty_and_all_unavailable_sections() {
    assert!(visible_rows(&[], false, None).next().is_none());
    let rows = [Row::missing("Battery", "No battery detected")];
    assert!(visible_rows(&rows, false, None).next().is_none());
    assert_eq!(visible_rows(&rows, true, None).next(), Some(&rows[0]));
}

// Positive tests
#[test]
fn dashboard_rows_refresh_live_values_and_temperature_units() {
    let mut info = fixture_system();
    info.gpus.push("Fixture adapter".into());
    let mut snapshot = Snapshot {
        cpu_mhz: Some(2400),
        temperatures: vec![Temperature {
            id: "fixture".into(),
            label: "Fixture zone".into(),
            group: Group::Gpu,
            celsius: Some(20.0),
        }],
        ..Snapshot::default()
    };
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(rows.cpu.iter().any(|row| row.value == "2400 MHz"));
    assert!(rows.graphics.iter().any(|row| row.value.contains("20.0")));

    snapshot.cpu_mhz = Some(2800);
    rows.update_live(&info, &snapshot, TemperatureUnit::Fahrenheit);
    assert!(rows.cpu.iter().any(|row| row.value == "2800 MHz"));
    assert!(rows.graphics.iter().any(|row| row.value.contains("68.0")));
}

#[test]
fn dashboard_replaces_initial_battery_message_and_refreshes_readings() {
    let info = fixture_system();
    let mut snapshot = Snapshot::default();
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "Battery information unavailable")
    );
    snapshot.battery_availability = BatteryAvailability::Available;
    snapshot.batteries.push(Battery {
        label: "Battery 1".into(),
        charge_percent: Some(50),
        remaining_mwh: Some(20_000),
        design_mwh: Some(50_000),
        full_mwh: Some(40_000),
        cycle_count: Some(10),
        retention_percent: Some(80),
        power_state: BatteryPowerState::Charging,
        rate_mw: Some(10_000),
        temperature_tenth_kelvin: None,
        estimated_minutes: Some(120),
    });
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(rows.power.iter().any(|row| row.value == "50% charge"));
    for (label, value) in [
        ("Design", "50000 mWh"),
        ("Full charge", "40000 mWh"),
        ("Cycles", "10"),
    ] {
        assert!(
            rows.power
                .iter()
                .any(|row| row.label == label && row.value == value && !row.missing)
        );
    }
    let capacity_fields: Vec<_> = rows
        .power
        .iter()
        .filter(|row| matches!(row.label, "Full charge" | "Design"))
        .map(|row| (row.label, row.value.as_str()))
        .collect();
    assert_eq!(
        capacity_fields,
        [("Full charge", "40000 mWh"), ("Design", "50000 mWh")]
    );
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "10.00 W battery rate")
    );
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "Estimated: 120 min to full")
    );
    snapshot.batteries[0].charge_percent = Some(51);
    snapshot.batteries[0].design_mwh = None;
    snapshot.batteries[0].full_mwh = None;
    snapshot.batteries[0].cycle_count = None;
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(rows.power.iter().any(|row| row.value == "51% charge"));
    for label in ["Design", "Full charge", "Cycles"] {
        assert!(
            rows.power
                .iter()
                .any(|row| row.label == label && row.value == "unavailable" && row.missing)
        );
    }
    let mut second = snapshot.batteries[0].clone();
    second.label = "Battery 2".into();
    second.charge_percent = Some(25);
    snapshot.batteries.push(second);
    snapshot.battery_availability = BatteryAvailability::Partial;
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(rows.power.iter().any(|row| row.value == "Battery 1"));
    assert!(rows.power.iter().any(|row| row.value == "Battery 2"));
    assert!(rows.power.iter().any(|row| row.value == "25% charge"));
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "Some battery information is unavailable")
    );
}

#[test]
fn battery_rows_keep_previously_displayed_fields_when_readings_disappear_and_recover() {
    let info = fixture_system();
    let mut snapshot = Snapshot {
        battery_availability: BatteryAvailability::Available,
        charger_watts: Some(65),
        batteries: vec![Battery {
            label: "Battery 1".into(),
            charge_percent: Some(50),
            remaining_mwh: None,
            design_mwh: Some(50_000),
            full_mwh: Some(40_000),
            cycle_count: Some(10),
            retention_percent: None,
            power_state: BatteryPowerState::Charging,
            rate_mw: Some(1000),
            temperature_tenth_kelvin: None,
            estimated_minutes: Some(69),
        }],
        ..Snapshot::default()
    };
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    for (label, value) in [
        ("Charge", "50% charge"),
        ("State", "Charging"),
        ("Battery rate", "1.00 W battery rate"),
        ("Time estimate", "Estimated: 69 min to full"),
    ] {
        assert!(
            rows.power
                .iter()
                .any(|row| row.label == label && row.value == value)
        );
    }
    snapshot.charger_watts = None;
    snapshot.batteries[0].estimated_minutes = None;
    snapshot.batteries[0].rate_mw = None;
    snapshot.batteries[0].cycle_count = None;
    snapshot.batteries[0].design_mwh = None;
    snapshot.batteries[0].full_mwh = None;
    snapshot.batteries[0].power_state = BatteryPowerState::Unknown;
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    assert!(
        rows.power
            .iter()
            .any(|row| row.label == "State" && row.value == "Unknown")
    );
    for (label, text) in [
        ("Charger", "Wattage unavailable"),
        ("Design", "unavailable"),
        ("Full charge", "unavailable"),
        ("Cycles", "unavailable"),
        ("Battery rate", "Charge/discharge rate unavailable"),
        ("Time estimate", "Time estimate unavailable"),
    ] {
        let index = rows
            .power
            .iter()
            .position(|row| row.label == label && row.value == text)
            .unwrap();
        assert!(rows.power[index].missing);
        assert!(rows.power_visible[index]);
    }
    let never_seen = rows
        .power
        .iter()
        .position(|row| row.value == "Remaining capacity unavailable")
        .unwrap();
    assert!(!rows.power_visible[never_seen]);

    snapshot.batteries[0].estimated_minutes = Some(42);
    snapshot.batteries[0].power_state = BatteryPowerState::Charging;
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    let recovered = rows
        .power
        .iter()
        .position(|row| row.value == "Estimated: 42 min to full")
        .unwrap();
    assert!(rows.power_visible[recovered]);
}

// Negative tests
#[test]
fn unavailable_placeholders_do_not_become_readings_or_survive_a_new_session() {
    let info = fixture_system();
    let mut snapshot = Snapshot {
        battery_availability: BatteryAvailability::Available,
        batteries: vec![battery("Battery 1", None)],
        ..Snapshot::default()
    };
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(true);
    assert!(battery_field_visible(&rows, "Battery 1", "Time estimate"));
    rows.update_power_visibility(false);
    assert!(!battery_field_visible(&rows, "Battery 1", "Time estimate"));

    snapshot.batteries[0] = battery("Battery 1", Some(50));
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    snapshot.batteries[0] = battery("Battery 1", None);
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    assert!(battery_field_visible(&rows, "Battery 1", "Time estimate"));

    let mut new_session = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    new_session.update_power_visibility(false);
    assert!(!battery_field_visible(
        &new_session,
        "Battery 1",
        "Time estimate"
    ));
}

#[test]
fn battery_visibility_is_per_slot_and_survives_temporarily_missing_other_slots() {
    let info = fixture_system();
    let mut snapshot = Snapshot {
        battery_availability: BatteryAvailability::Available,
        batteries: vec![battery("Battery 1", None), battery("Battery 2", Some(50))],
        ..Snapshot::default()
    };
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);

    snapshot.batteries.truncate(1);
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    snapshot.batteries.push(battery("Battery 2", None));
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    rows.update_power_visibility(false);
    assert!(!battery_field_visible(&rows, "Battery 1", "Time estimate"));
    assert!(battery_field_visible(&rows, "Battery 2", "Time estimate"));
}

// Positive tests
#[test]
fn dashboard_uses_regional_number_separators_for_battery_and_clocks() {
    let info = fixture_system();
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
    let rows = DashboardRows::new(&info, &snapshot, TemperatureUnit::Celsius, de);
    for (label, value) in [
        ("Design", "50.000 mWh"),
        ("Full charge", "40.000 mWh"),
        ("Cycles", "1.200"),
        ("Battery rate", "-1,47 W battery rate"),
        ("Time estimate", "Estimated: 1.200 min remaining"),
    ] {
        assert!(
            rows.power
                .iter()
                .any(|row| row.label == label && row.value == value)
        );
    }
    assert!(rows.cpu.iter().any(|row| row.value == "2.400 MHz"));
    assert_eq!(
        super::format_temperature(Some(54.7), TemperatureUnit::Celsius, &rows.numbers),
        "54,7 \u{b0}C"
    );
}

// Positive tests
#[test]
fn device_headings_are_visually_separated_without_promoting_missing_rows() {
    for (card, row) in [
        (super::Card::Network, Row::found("", "Ethernet 1")),
        (super::Card::Bluetooth, Row::found("", "Bluetooth 1")),
        (
            super::Card::OpticalDrives,
            Row::found("", "Optical drive 1"),
        ),
        (super::Card::Memory, Row::found("", "Memory module 1")),
        (super::Card::Power, Row::found("Battery", "Battery 1")),
        (super::Card::Storage, Row::found("Drive", "Drive 1")),
    ] {
        assert!(super::device_heading(card, &row));
        assert_eq!(super::row_top_gap(card, 2, &row), 12);
    }
    assert!(!super::device_heading(
        super::Card::Power,
        &Row::missing("Battery", "No battery detected")
    ));
    assert!(!super::device_heading(
        super::Card::Storage,
        &Row::missing("Drive", "unavailable")
    ));
}

#[test]
fn dashboard_distinguishes_setupapi_and_dxcore_gpu_inventories() {
    let mut info = fixture_system();
    info.gpus = vec!["Same GPU".into(), "Same GPU".into()];
    let adapter = |index| DxCoreAdapter {
        hardware_type: DxCoreHardwareType::Gpu,
        index,
        driver_description: None,
        integrated: None,
        dedicated_memory_bytes: None,
        shared_memory_bytes: None,
        physical: Vec::new(),
    };
    let dxcore = DxCoreSnapshot {
        adapters: vec![adapter(0), adapter(1)],
    };
    let mut rows = fixture_rows(&info, &Snapshot::default(), TemperatureUnit::Celsius);
    rows.update_live_with_dxcore(
        &info,
        &Snapshot::default(),
        TemperatureUnit::Celsius,
        &dxcore,
    );
    let headings: Vec<_> = rows
        .graphics
        .iter()
        .filter(|row| super::device_heading(super::Card::Graphics, row))
        .map(|row| row.value.as_str())
        .collect();
    assert_eq!(
        headings,
        [
            "GPU 1",
            "GPU 2",
            "Unattributed readings",
            "DXCore GPU 1 (separate inventory)",
            "DXCore GPU 2 (separate inventory)"
        ]
    );
    assert_eq!(
        super::row_top_gap(super::Card::Graphics, 0, &rows.graphics[0]),
        0
    );
    let second = rows
        .graphics
        .iter()
        .position(|row| row.value == "GPU 2")
        .unwrap();
    assert_eq!(
        super::row_top_gap(super::Card::Graphics, second, &rows.graphics[second]),
        12
    );
}

#[test]
fn dashboard_shows_dxcore_gpu_metrics_without_attributing_them_to_the_npu() {
    let mut info = fixture_system();
    info.gpus.push("Fixture GPU".into());
    info.npus.push("Fixture NPU".into());
    let dxcore = DxCoreSnapshot {
        adapters: vec![DxCoreAdapter {
            hardware_type: DxCoreHardwareType::Gpu,
            index: 0,
            driver_description: Some("Fixture driver".into()),
            integrated: Some(false),
            dedicated_memory_bytes: Some(8 * 1024 * 1024 * 1024),
            shared_memory_bytes: Some(2 * 1024 * 1024 * 1024),
            physical: vec![DxCorePhysicalAdapter {
                index: 0,
                engine_count: Some(1),
                temperature_celsius: Some(56.5),
                dedicated_memory: Some(DxCoreMemoryUsage {
                    committed_bytes: 1024 * 1024 * 1024,
                    resident_bytes: 512 * 1024 * 1024,
                }),
                shared_memory: None,
                memory_frequency_hertz: Some(1_200_000_000),
                engines: vec![DxCoreEngine {
                    index: 0,
                    utilization_percent: Some(42.0),
                    frequency_hertz: Some(1_800_000_000),
                }],
            }],
        }],
    };
    let mut rows = fixture_rows(&info, &Snapshot::default(), TemperatureUnit::Celsius);
    rows.update_live_with_dxcore(
        &info,
        &Snapshot::default(),
        TemperatureUnit::Celsius,
        &dxcore,
    );

    assert!(rows.graphics.iter().any(|row| row.value == "56.5 °C"));
    assert!(
        rows.graphics
            .iter()
            .any(|row| row.value == "Engine 1: 42.0%")
    );
    assert!(
        rows.graphics
            .iter()
            .any(|row| row.value == "Engine 1: 1800 MHz")
    );
    assert!(rows.graphics.iter().any(|row| row.value == "1200 MHz"));
    assert!(
        rows.graphics
            .iter()
            .any(|row| row.label == "Engine count" && row.value == "1" && !row.missing)
    );
    assert!(
        rows.graphics
            .iter()
            .any(|row| row.label == "Shared use" && row.value == "unavailable" && row.missing)
    );
    assert!(
        rows.neural
            .iter()
            .any(|row| row.label == "DXCore" && row.missing)
    );
    assert!(
        !rows
            .neural
            .iter()
            .any(|row| row.label == "DXCore temperature")
    );
}

// Negative tests: a missing adapter must not acquire a temperature card row.
#[test]
fn dashboard_rows_do_not_attribute_readings_to_missing_adapters() {
    let info = fixture_system();
    let snapshot = Snapshot {
        temperatures: vec![Temperature {
            id: "fixture".into(),
            label: "Fixture zone".into(),
            group: Group::Gpu,
            celsius: Some(20.0),
        }],
        ..Snapshot::default()
    };
    let rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(!rows.graphics.iter().any(|row| row.value.contains("20.0")));
    assert!(!rows.cpu.iter().any(|row| row.label == "Current clock"));
}

#[test]
fn dashboard_distinguishes_unavailable_inventory_from_confirmed_empty() {
    let info = fixture_system();
    let mut snapshot = Snapshot::default();
    let mut rows = fixture_rows(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "Battery information unavailable")
    );
    snapshot.battery_availability = BatteryAvailability::NoBattery;
    rows.update_live(&info, &snapshot, TemperatureUnit::Celsius);
    assert!(
        rows.power
            .iter()
            .any(|row| row.value == "No battery detected")
    );
}

// Positive test: drive-specific health and temperatures remain attached to ordinal labels.
#[test]
fn storage_rows_keep_per_drive_health_and_allow_endurance_over_one_hundred() {
    let info = fixture_system();
    let snapshot = StorageSnapshot {
        availability: StorageAvailability::Available,
        devices: vec![
            StorageDevice {
                label: "Drive 1".into(),
                model: Some("Example NVMe drive".into()),
                bus: Some(StorageBus::Nvme),
                location: StorageLocation::Internal,
                handle_opened: true,
                capacity_bytes: Some(512 * 1024 * 1024 * 1024),
                device_temperature_celsius: Some(48),
                nvme_health: Some(NvmeHealth {
                    critical_warning: 0,
                    temperature_celsius: Some(46),
                    available_spare_percent: Some(92),
                    available_spare_threshold_percent: Some(10),
                    percentage_used: 125,
                    media_errors: Some(0),
                    power_on_hours: Some(360),
                }),
                ..StorageDevice::default()
            },
            StorageDevice {
                label: "Drive 2".into(),
                model: Some("Portable USB drive".into()),
                bus: Some(StorageBus::Usb),
                location: StorageLocation::External,
                handle_opened: true,
                capacity_bytes: Some(1024 * 1024 * 1024),
                ..StorageDevice::default()
            },
        ],
    };
    let mut rows = fixture_rows(&info, &Snapshot::default(), TemperatureUnit::Celsius);
    rows.update_storage(&snapshot, TemperatureUnit::Celsius);

    assert!(rows.storage.iter().any(|row| row.value == "Drive 1"));
    assert!(rows.storage.iter().any(|row| row.value == "Drive 2"));
    assert!(
        rows.storage.iter().any(|row| {
            row.label == "Model" && row.value == "Example NVMe drive" && !row.missing
        })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Connection" && row.value == "NVMe" && !row.missing })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Drive type" && row.value == "Internal" && !row.missing })
    );
    assert!(
        rows.storage.iter().any(|row| {
            row.label == "Model" && row.value == "Portable USB drive" && !row.missing
        })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Connection" && row.value == "USB" && !row.missing })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Drive type" && row.value == "External" && !row.missing })
    );
    assert!(rows.storage.iter().any(|row| row.value == "512.0 GiB"));
    assert!(rows.storage.iter().any(|row| row.value == "48.0 \u{b0}C"));
    assert!(rows.storage.iter().any(|row| row.value == "125% estimate"));
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Media errors" && row.value == "0" && !row.missing })
    );
    assert!(rows.storage.iter().any(|row| {
        row.label == "NVMe health"
            && row.value == "Unavailable (unsupported or query failed)"
            && row.missing
    }));
}

// Negative test: missing properties remain unavailable rather than becoming zero or healthy.
#[test]
fn storage_rows_do_not_treat_missing_queries_as_healthy_values() {
    let info = fixture_system();
    let snapshot = StorageSnapshot {
        availability: StorageAvailability::Available,
        devices: vec![StorageDevice {
            label: "Drive 1".into(),
            handle_opened: true,
            ..StorageDevice::default()
        }],
    };
    let mut rows = fixture_rows(&info, &Snapshot::default(), TemperatureUnit::Celsius);
    rows.update_storage(&snapshot, TemperatureUnit::Celsius);

    assert!(rows.storage.iter().all(|row| row.value != "0"));
    assert!(rows.storage.iter().any(|row| {
        row.label == "Readings"
            && row.value == "Unavailable (unsupported or query failed)"
            && row.missing
    }));
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Model" && row.value == "unavailable" && row.missing })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Connection" && row.value == "unavailable" && row.missing })
    );
    assert!(
        rows.storage
            .iter()
            .any(|row| { row.label == "Drive type" && row.value == "unknown" && row.missing })
    );
    assert!(!rows.storage.iter().any(|row| row.value.contains("healthy")));
}

// Positive tests
#[test]
fn stacks_share_a_cursor_only_below_the_scaled_breakpoint() {
    for dpi in [96, 144, 192] {
        let scale = |v: i32| v * dpi / 96;
        for wide in [false, true] {
            let mut columns = Columns::new(scale(804) - i32::from(!wide), -20, scale);
            let sensors = columns.place(Card::Temperatures, 300);
            let cpu = columns.place(Card::Processor, 50);
            let app = columns.place(Card::App, 70);
            if wide {
                assert_eq!(sensors.top, cpu.top);
                assert!(cpu.left > sensors.right);
                assert_eq!(app.left, cpu.left);
                assert_eq!(columns.bottom(), sensors.bottom);
            } else {
                assert!(cpu.top > sensors.bottom);
                assert_eq!(sensors.left, cpu.left);
                assert_eq!(columns.bottom(), app.bottom);
            }
            assert!(app.top > cpu.bottom);
        }
    }
}

#[test]
fn displays_and_mainboard_follow_system_before_other_left_column_cards() {
    for width in [400, 900] {
        let mut columns = Columns::new(width, 10, |v| v);
        let system = columns.place(Card::System, 100);
        let displays = columns.place(Card::Displays, 140);
        let mainboard = columns.place(Card::Mainboard, 80);
        let storage = columns.place(Card::Storage, 70);
        let fans = columns.place(Card::Fans, 60);
        let cpu = columns.place(Card::Processor, 100);
        assert_eq!(displays.left, system.left);
        assert_eq!(displays.top, system.bottom + 12);
        assert_eq!(mainboard.left, system.left);
        assert_eq!(mainboard.top, displays.bottom + 12);
        assert_eq!(storage.top, mainboard.bottom + 12);
        assert_eq!(fans.top, storage.bottom + 12);
        if width == 900 {
            assert!(cpu.left > system.right);
        } else {
            assert_eq!(cpu.left, system.left);
            assert!(cpu.top > fans.bottom);
        }
    }
}

#[test]
fn processor_cards_stay_in_order_before_memory() {
    for width in [400, 900] {
        let mut columns = Columns::new(width, 0, |v| v);
        let cpu = columns.place(Card::Processor, 100);
        let gpu = columns.place(Card::Graphics, 100);
        let npu = columns.place(Card::NeuralProcessing, 100);
        let memory = columns.place(Card::Memory, 100);
        assert_eq!(cpu.top, 0);
        assert!(cpu.bottom < gpu.top);
        assert!(gpu.bottom < npu.top);
        assert!(npu.bottom < memory.top);
        assert_eq!(cpu.left, gpu.left);
        assert_eq!(gpu.left, npu.left);
    }
    assert_eq!(Card::Processor.title(), "Central Processing Unit (CPU)");
    assert_eq!(Card::Graphics.title(), "Graphics Processing Unit (GPU)");
    assert_eq!(
        Card::NeuralProcessing.title(),
        "Neural Processing Unit (NPU)"
    );
}

// Negative and boundary tests
#[test]
fn only_clipped_content_requires_scrolling() {
    for margin in [16, 20, 32] {
        assert_eq!(scroll_limit(997, 1000, margin), 0);
        assert_eq!(scroll_limit(1000, 1000, margin), 0);
        for bottom in [1001, 2800] {
            assert_eq!(bottom - scroll_limit(bottom, 1000, margin), 1000 - margin);
        }
    }
}

#[test]
fn shared_label_width_aligns_values_and_preserves_a_value_column() {
    let standard = shared_label_width(348, 124, 160, 118);
    assert_eq!(standard, 160);
    assert_eq!(348 - standard - ROW_COLUMN_GAP / 2, 182);

    let narrow = shared_label_width(200, 124, 160, 118);
    assert_eq!(narrow, 82);
    assert_eq!(200 - narrow - ROW_COLUMN_GAP / 2, 112);

    assert_eq!(shared_label_width(96, 124, 160, 118), 1);
}

#[test]
fn row_columns_keep_the_same_gap_at_each_dpi() {
    for (dpi, expected_gap) in [(96, 12), (144, 18), (192, 24)] {
        let scale = |value: i32| (value * dpi + 48) / 96;
        let (label_right, value_left) = row_column_edges(20, 140, scale);
        assert_eq!(value_left - label_right, expected_gap);
    }
}

#[test]
fn label_colons_are_used_only_for_labeled_rows() {
    assert!(labeled_row("Temperature"));
    assert!(!labeled_row(""));
}

// Positive tests
#[test]
fn section_clipboard_text_formats_only_rows_visible_in_the_dashboard() {
    let rows = [
        Row::found("Current clock", "2,400 MHz"),
        Row::missing("Unavailable field", "n/a"),
        Row::found("", "Second adapter"),
    ];

    assert_eq!(
        section_clipboard_text("Processor", &rows, false, None),
        "Processor\r\nCurrent clock: 2,400 MHz\r\nSecond adapter"
    );
    assert_eq!(
        section_clipboard_text("Processor", &rows, false, Some(&[false, true, false])),
        "Processor\r\nCurrent clock: 2,400 MHz\r\nUnavailable field: n/a\r\nSecond adapter"
    );
}

// Negative tests
#[test]
fn section_clipboard_text_omits_unavailable_rows_when_the_dashboard_hides_them() {
    let rows = [Row::missing("Fan", "n/a")];

    assert_eq!(section_clipboard_text("Fans", &rows, false, None), "Fans");
}

fn hints() -> Hints {
    let button = Area {
        left: 20,
        top: 50,
        right: 50,
        bottom: 80,
    };
    Hints {
        buttons: vec![
            Hint {
                target: HintTarget::Information(Card::Fans),
                button,
                text: "RPM",
            },
            Hint {
                target: HintTarget::Information(Card::App),
                button: Area {
                    top: 150,
                    bottom: 180,
                    ..button
                },
                text: "RAM",
            },
        ],
        ..Hints::default()
    }
}

#[test]
fn hover_opens_and_switches_notes_without_repainting_on_every_move() {
    let mut hints = hints();
    assert!(hints.hover(Some((20, 50))));
    assert_eq!(hints.open, Some(HintTarget::Information(Card::Fans)));
    hints.popup = Some(Area {
        left: 10,
        top: 80,
        right: 50,
        bottom: 120,
    });
    assert!(!hints.hover(Some((30, 79))));
    assert!(!hints.hover(Some((30, 80))));
    assert_eq!(hints.open, Some(HintTarget::Information(Card::Fans)));
    assert!(hints.hover(Some((30, 160))));
    assert_eq!(hints.open, Some(HintTarget::Information(Card::App)));
    assert!(hints.hover(Some((50, 160))));
    assert_eq!(hints.open, None);
    assert!(hints.hover(Some((30, 160))));
    assert!(hints.hover(None));
    assert_eq!(hints.open, None);
}

#[test]
fn escape_stays_dismissed_until_reentry_and_pointer_exit_respects_keyboard_focus() {
    let mut hints = hints();
    hints.hover(Some((30, 60)));
    hints.dismiss();
    assert!(!hints.hover(Some((31, 60))));
    assert_eq!(hints.open, None);
    hints.hover(None);
    assert!(hints.hover(Some((31, 60))));
    assert_eq!(hints.tab(true), Some(hints.buttons[1].button));
    assert_eq!(hints.tab(false), Some(hints.buttons[0].button));
    hints.open = hints.focused;
    assert!(!hints.hover(None));
    assert_eq!(hints.open, Some(HintTarget::Information(Card::Fans)));
    assert_eq!(hints.focused, Some(HintTarget::Information(Card::Fans)));
}

// Positive tests
#[test]
fn copy_button_has_a_keyboard_focus_target_and_hover_hint() {
    let button = Area {
        left: 80,
        top: 50,
        right: 122,
        bottom: 76,
    };
    let mut hints = Hints {
        buttons: vec![Hint {
            target: HintTarget::Copy(SectionId::Processor),
            button,
            text: "Copy visible processor values.",
        }],
        ..Hints::default()
    };

    assert!(hints.hover(Some((90, 60))));
    assert_eq!(hints.open, Some(HintTarget::Copy(SectionId::Processor)));
    assert_eq!(hints.tab(false), Some(button));
    assert_eq!(hints.focused, Some(HintTarget::Copy(SectionId::Processor)));
}

#[test]
fn popups_touch_the_hover_target_and_stay_inside_the_scrolled_viewport() {
    let bounds = Area {
        left: 8,
        top: 36,
        right: 340,
        bottom: 270,
    };
    for top in [20, 130, 255] {
        let button = Area {
            left: 295,
            top,
            right: 325,
            bottom: top + 30,
        };
        let popup = hint_area(
            button,
            bounds,
            356,
            |width| if width < 332 { 145 } else { 120 },
        );
        assert!(popup.top >= bounds.top && popup.bottom <= bounds.bottom);
        assert!(popup.left >= bounds.left && popup.right <= bounds.right);
        if top == 130 {
            assert_eq!(popup.right, button.left);
            assert_eq!(popup.bottom - popup.top, 145);
        }
        if top == 20 {
            assert_eq!(popup.top, button.bottom);
        }
        if top == 255 {
            assert_eq!(popup.bottom, button.top);
        }
    }
}

#[test]
fn centers_on_the_screen_not_on_the_area_above_the_taskbar() {
    let screen = Area {
        left: 0,
        top: 0,
        right: 2880,
        bottom: 1920,
    };
    let work = Area {
        bottom: 1848,
        ..screen
    };
    // Equal gaps above and below on the screen; the window ends above the
    // taskbar, so nothing needs to move.
    assert_eq!(centered_origin(screen, work, 828, 1663), (1026, 128));
}

#[test]
fn stays_clear_of_the_taskbar_when_centering_would_overlap_it() {
    let screen = Area {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let taskbar_below = Area {
        bottom: 1040,
        ..screen
    };
    // Centered, and it ends exactly at the taskbar, so nothing moves.
    assert_eq!(centered_origin(screen, taskbar_below, 800, 1000), (560, 40));
    // Centered would be y = 25 and end at 1055, under the taskbar: moved up.
    assert_eq!(centered_origin(screen, taskbar_below, 800, 1030), (560, 10));

    let taskbar_above = Area { top: 40, ..screen };
    // Centered would start at y = 25, under a taskbar along the top: moved down.
    assert_eq!(centered_origin(screen, taskbar_above, 800, 1030), (560, 40));
}

#[test]
fn an_area_contains_its_left_and_top_edges_but_not_the_right_and_bottom() {
    let area = Area {
        left: 10,
        top: 20,
        right: 30,
        bottom: 40,
    };
    assert!(area.contains(10, 20));
    assert!(area.contains(29, 39));
    assert!(!area.contains(30, 39));
    assert!(!area.contains(29, 40));
    assert!(!area.contains(9, 25));
}

#[test]
fn a_window_larger_than_the_work_area_keeps_its_corner_visible() {
    let screen = Area {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };
    assert_eq!(centered_origin(screen, screen, 1200, 900), (0, 0));
}

#[test]
fn formats_temperatures_in_the_chosen_unit_and_missing_readings() {
    assert_eq!(
        format_temperature(Some(54.7), TemperatureUnit::Celsius),
        "54.7 \u{b0}C"
    );
    assert_eq!(
        format_temperature(Some(54.7), TemperatureUnit::Fahrenheit),
        "130.5 \u{b0}F"
    );
    assert_eq!(format_temperature(None, TemperatureUnit::Celsius), "n/a");
    assert_eq!(format_temperature(None, TemperatureUnit::Fahrenheit), "n/a");
}

#[test]
fn heat_changes_exactly_at_the_thresholds() {
    assert_eq!(heat(59.9), Heat::Cool);
    assert_eq!(heat(WARM_FROM_C), Heat::Warm);
    assert_eq!(heat(79.9), Heat::Warm);
    assert_eq!(heat(HOT_FROM_C), Heat::Hot);
}

#[test]
fn bar_fraction_is_clamped() {
    assert_eq!(bar_fraction(-5.0), 0.0);
    assert_eq!(bar_fraction(50.0), 0.5);
    assert_eq!(bar_fraction(250.0), 1.0);
}

// Positive tests
#[test]
fn section_layout_round_trips_stable_ids_and_column_order() {
    let layout = SectionLayout::default();
    let placements: Vec<_> = layout.placements().collect();
    assert_eq!(placements.len(), SectionId::ALL.len());
    assert_eq!(
        placements
            .iter()
            .map(|placement| placement.section)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        SectionId::ALL.len()
    );
    assert_eq!(SectionLayout::parse(Some(&layout.encode())), layout);
    assert_eq!(layout.column(SectionId::App), Some(LayoutColumn::Balanced));
}

#[test]
fn network_and_bluetooth_cards_are_in_the_default_dashboard_layout() {
    let layout = SectionLayout::default();

    assert_eq!(SectionId::Network.card().title(), "Network");
    assert_eq!(SectionId::Bluetooth.card().title(), "Bluetooth");
    assert_eq!(layout.column(SectionId::Network), Some(LayoutColumn::Right));
    assert_eq!(
        layout.column(SectionId::Bluetooth),
        Some(LayoutColumn::Right)
    );
}

#[test]
fn sections_collapse_independently_and_round_trip_with_the_layout() {
    let mut layout = SectionLayout::default();
    layout.toggle_collapsed(SectionId::System);
    layout.toggle_collapsed(SectionId::Temperatures);

    assert!(layout.is_collapsed(SectionId::System));
    assert!(!layout.is_collapsed(SectionId::Displays));
    assert!(layout.is_collapsed(SectionId::Temperatures));
    assert_eq!(SectionLayout::parse(Some(&layout.encode())), layout);

    layout.toggle_collapsed(SectionId::System);
    assert!(!layout.is_collapsed(SectionId::System));
    assert!(layout.is_collapsed(SectionId::Temperatures));
}

#[test]
fn legacy_section_layouts_restore_every_section_expanded() {
    let layout = SectionLayout::parse(Some("v1;system:R"));

    assert_eq!(layout.column(SectionId::System), Some(LayoutColumn::Right));
    assert!(
        SectionId::ALL
            .into_iter()
            .all(|section| !layout.is_collapsed(section))
    );
}

#[test]
fn section_layout_moves_within_and_between_columns_without_duplicates() {
    let mut layout = SectionLayout::default();
    assert!(layout.move_before(SectionId::System, SectionId::Power, false));
    assert_eq!(
        layout
            .placements()
            .filter(|placement| placement.column == LayoutColumn::Left)
            .map(|placement| placement.section)
            .collect::<Vec<_>>(),
        [
            SectionId::Displays,
            SectionId::Mainboard,
            SectionId::System,
            SectionId::Power,
            SectionId::Fans,
            SectionId::Temperatures,
            SectionId::Storage,
            SectionId::OpticalDrives
        ]
    );
    assert!(layout.move_before(SectionId::System, SectionId::Processor, true));
    assert_eq!(layout.column(SectionId::System), Some(LayoutColumn::Right));
    assert_eq!(
        layout
            .placements()
            .filter(|placement| placement.section == SectionId::System)
            .count(),
        1
    );
    assert!(layout.move_one_step(SectionId::System, false));
    assert_eq!(layout.position(SectionId::System), Some(0));
}

// Negative tests
#[test]
fn section_layout_recovers_from_missing_malformed_duplicate_and_unknown_entries() {
    let default = SectionLayout::default();
    for saved in [
        None,
        Some("v3;system:L"),
        Some("v2;system:L"),
        Some("v2;system:L:X"),
        Some("v2;system:L:C:extra"),
        Some("v1;system:bad"),
    ] {
        assert_eq!(SectionLayout::parse(saved), default);
    }

    let recovered = SectionLayout::parse(Some(
        "v1;system:R;system:L;future-section:L;displays:R;processor:L",
    ));
    assert_eq!(
        recovered.column(SectionId::System),
        Some(LayoutColumn::Right)
    );
    assert_eq!(
        recovered
            .placements()
            .filter(|placement| placement.section == SectionId::System)
            .count(),
        1
    );
    assert_eq!(
        recovered.column(SectionId::Mainboard),
        Some(LayoutColumn::Left)
    );
    assert_eq!(recovered.placements().count(), SectionId::ALL.len());
    assert!(!SectionLayout::default().move_to(SectionId::System, LayoutColumn::Balanced, 0));
}

#[test]
fn narrow_windows_keep_every_section_in_order_in_one_nonoverlapping_stack() {
    let layout = SectionLayout::default();
    let mut columns = Columns::new(400, 0, |value| value);
    let areas: Vec<_> = layout
        .placements()
        .map(|placement| columns.place_in(40, placement.column))
        .collect();
    assert_eq!(areas.len(), SectionId::ALL.len());
    assert!(areas.windows(2).all(|pair| pair[0].bottom < pair[1].top));
    assert!(areas.iter().all(|area| area.left == areas[0].left));
}
