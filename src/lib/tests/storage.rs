use super::platform::{query_device_with, read_device, read_device_with};
use super::*;
use std::fs::File;
use std::os::windows::io::IntoRawHandle;
use windows_sys::Win32::Foundation::{ERROR_INVALID_DATA, HANDLE, INVALID_HANDLE_VALUE};

fn write_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn temperature_response(values: &[i16]) -> Vec<u8> {
    let size = 24 + values.len() * 16;
    let mut data = vec![0; size];
    write_u32(&mut data, 0, size as u32);
    write_u32(&mut data, 4, size as u32);
    write_u16(&mut data, 12, values.len() as u16);
    for (index, value) in values.iter().enumerate() {
        write_u16(&mut data, 24 + index * 16, index as u16);
        write_u16(&mut data, 26 + index * 16, *value as u16);
    }
    data
}

fn nvme_response() -> Vec<u8> {
    let mut data = vec![0; 48 + 512];
    write_u32(&mut data, 0, 48);
    write_u32(&mut data, 4, 48);
    write_u32(&mut data, 8, 3);
    write_u32(&mut data, 12, 2);
    write_u32(&mut data, 16, 2);
    write_u32(&mut data, 24, 40);
    write_u32(&mut data, 28, 512);
    let log = &mut data[48..];
    log[0] = 0b0000_0101;
    write_u16(log, 1, 300);
    log[3] = 97;
    log[4] = 10;
    log[5] = 125;
    log[128..136].copy_from_slice(&12u64.to_le_bytes());
    log[160..168].copy_from_slice(&9u64.to_le_bytes());
    data
}

fn storage_descriptor(bus: u32, total_size: u32) -> Vec<u8> {
    let mut data = vec![0; 36];
    write_u32(&mut data, 0, 36);
    write_u32(&mut data, 4, total_size);
    write_u32(&mut data, 28, bus);
    data
}

// Positive tests
#[test]
fn storage_queries_use_the_fixed_read_only_request_shapes() {
    let queries = [
        (
            Query::Connection,
            0x002d_1400,
            vec![0, 0, 0, 0, 0, 0, 0, 0, 0],
            36,
        ),
        (Query::Capacity, 0x0007_405c, Vec::new(), 8),
        (
            Query::DeviceTemperature,
            0x002d_1400,
            vec![52, 0, 0, 0, 0, 0, 0, 0, 0],
            4096,
        ),
        (
            Query::AdapterTemperature,
            0x002d_1400,
            vec![51, 0, 0, 0, 0, 0, 0, 0, 0],
            4096,
        ),
    ];
    for (kind, expected_code, expected_input, expected_output_size) in queries {
        let response = [0x12, 0x34, 0x56];
        let result = query_device_with(kind, |code, input, input_size, output, output_size| {
            assert_eq!(code, expected_code);
            assert_eq!(input, expected_input);
            assert_eq!(input_size as usize, expected_input.len());
            assert_eq!(output_size as usize, expected_output_size);
            assert!(output.len() >= response.len());
            output[..response.len()].copy_from_slice(&response);
            Ok(response.len() as u32)
        })
        .unwrap();
        assert_eq!(result, response);
    }

    let result = query_device_with(
        Query::NvmeHealth,
        |code, input, input_size, output, output_size| {
            assert_eq!(code, 0x002d_1400);
            assert_eq!(input.len(), 48);
            assert_eq!(input_size, 48);
            assert_eq!(u32::from_le_bytes(input[0..4].try_into().unwrap()), 50);
            assert_eq!(u32::from_le_bytes(input[4..8].try_into().unwrap()), 0);
            assert_eq!(u32::from_le_bytes(input[8..12].try_into().unwrap()), 3);
            assert_eq!(u32::from_le_bytes(input[12..16].try_into().unwrap()), 2);
            assert_eq!(u32::from_le_bytes(input[16..20].try_into().unwrap()), 2);
            assert_eq!(u32::from_le_bytes(input[24..28].try_into().unwrap()), 40);
            assert_eq!(u32::from_le_bytes(input[28..32].try_into().unwrap()), 512);
            assert_eq!(output_size, 560);
            assert_eq!(output.len(), 560);
            Ok(0)
        },
    )
    .unwrap();
    assert!(result.is_empty());
}

// Positive tests
#[test]
fn storage_bus_types_report_supported_connections_and_conservative_locations() {
    for (raw, expected_bus, expected_label, expected_location) in [
        (1, StorageBus::Scsi, "SCSI", StorageLocation::Unknown),
        (2, StorageBus::Atapi, "ATAPI", StorageLocation::Internal),
        (3, StorageBus::Ata, "ATA", StorageLocation::Internal),
        (
            4,
            StorageBus::Ieee1394,
            "IEEE 1394",
            StorageLocation::External,
        ),
        (
            6,
            StorageBus::FibreChannel,
            "Fibre Channel",
            StorageLocation::Unknown,
        ),
        (7, StorageBus::Usb, "USB", StorageLocation::External),
        (8, StorageBus::Raid, "RAID", StorageLocation::Unknown),
        (9, StorageBus::Iscsi, "iSCSI", StorageLocation::Unknown),
        (10, StorageBus::Sas, "SAS", StorageLocation::Unknown),
        (11, StorageBus::Sata, "SATA", StorageLocation::Internal),
        (12, StorageBus::Sd, "SD", StorageLocation::Unknown),
        (13, StorageBus::Mmc, "MMC", StorageLocation::Unknown),
        (14, StorageBus::Virtual, "Virtual", StorageLocation::Unknown),
        (
            15,
            StorageBus::FileBackedVirtual,
            "File-backed virtual",
            StorageLocation::Unknown,
        ),
        (
            16,
            StorageBus::Spaces,
            "Storage Spaces",
            StorageLocation::Unknown,
        ),
        (17, StorageBus::Nvme, "NVMe", StorageLocation::Internal),
        (18, StorageBus::Scm, "SCM", StorageLocation::Unknown),
        (19, StorageBus::Ufs, "UFS", StorageLocation::Unknown),
    ] {
        let bus = parse_storage_bus(&storage_descriptor(raw, 64)).unwrap();
        assert_eq!(bus, expected_bus);
        assert_eq!(bus.label(), expected_label);
        assert_eq!(bus.location(), expected_location);
    }
}

// Negative tests
#[test]
fn malformed_or_unrecognized_storage_bus_descriptors_stay_unavailable() {
    assert_eq!(parse_storage_bus(&[]), None);
    let mut old_version = storage_descriptor(7, 36);
    write_u32(&mut old_version, 0, 35);
    assert_eq!(parse_storage_bus(&old_version), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(7, 35)), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(7, 36)[..28]), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(7, 36)[..32]), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(7, 36)[..35]), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(0, 36)), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(5, 36)), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(20, 36)), None);
    assert_eq!(parse_storage_bus(&storage_descriptor(u32::MAX, 36)), None);
}

// Positive tests
#[test]
fn disk_open_and_queries_use_mocked_read_only_handles() {
    let path = [65, 0];
    let mut calls = Vec::new();
    let device = read_device_with(
        &path,
        "Drive 1".into(),
        |actual, flags| {
            assert_eq!(actual, path);
            assert_eq!(flags, 0);
            File::open("NUL")
                .expect("open the Windows null device")
                .into_raw_handle()
        },
        |handle, kind| {
            assert!(!handle.is_null());
            calls.push(match kind {
                Query::Connection => "connection",
                Query::Capacity => "capacity",
                Query::DeviceTemperature => "device temperature",
                Query::AdapterTemperature => "adapter temperature",
                Query::NvmeHealth => "NVMe health",
            });
            match kind {
                Query::Connection => Err(5),
                Query::Capacity => Ok(8192i64.to_le_bytes().to_vec()),
                Query::DeviceTemperature => Ok(temperature_response(&[45])),
                Query::AdapterTemperature | Query::NvmeHealth => Err(5),
            }
        },
    )
    .expect("read the fixture device");

    assert!(device.handle_opened);
    assert_eq!(device.capacity_bytes, Some(8192));
    assert_eq!(device.device_temperature_celsius, Some(45));
    assert_eq!(
        calls,
        [
            "connection",
            "capacity",
            "device temperature",
            "adapter temperature",
            "NVMe health"
        ]
    );
}

// Negative tests
#[test]
fn disk_open_rejects_failed_handles_and_unterminated_paths() {
    let path = [65, 0];
    let failed_open = read_device_with(
        &path,
        "Drive 1".into(),
        |_, flags| {
            assert_eq!(flags, 0);
            INVALID_HANDLE_VALUE
        },
        |_: HANDLE, _| panic!("a failed disk open must not be queried"),
    );
    assert!(failed_open.is_none());
    assert!(
        read_device_with(
            &path,
            "Drive 1".into(),
            |_, _| std::ptr::null_mut(),
            |_, _| panic!("a null handle must not be queried")
        )
        .is_none()
    );

    let unterminated = read_device_with(
        &[65],
        "Drive 1".into(),
        |_, _| panic!("an unterminated path must not be opened"),
        |_: HANDLE, _| panic!("an unopened disk must not be queried"),
    );
    assert!(unterminated.is_none());
}

// Positive tests
#[test]
fn storage_temperature_uses_the_first_plausible_reported_sensor() {
    assert_eq!(
        parse_temperature(&temperature_response(&[i16::MIN, 52])),
        Some(52)
    );
}

#[test]
fn storage_readings_keep_valid_temperature_boundaries_and_all_query_results() {
    assert_eq!(
        parse_temperature(&temperature_response(&[-20, 150])),
        Some(-20)
    );
    let capacity = 1_000_000i64.to_le_bytes().to_vec();
    let connection = storage_descriptor(7, 64);
    let device_temperature = temperature_response(&[42]);
    let adapter_temperature = temperature_response(&[55]);
    let nvme = nvme_response();
    let mut calls = Vec::new();
    let device = device_from_queries("Drive 1".into(), true, &mut |query| {
        calls.push(match query {
            Query::Connection => "connection",
            Query::Capacity => "capacity",
            Query::DeviceTemperature => "device temperature",
            Query::AdapterTemperature => "adapter temperature",
            Query::NvmeHealth => "NVMe health",
        });
        match query {
            Query::Connection => Ok(connection.clone()),
            Query::Capacity => Ok(capacity.clone()),
            Query::DeviceTemperature => Ok(device_temperature.clone()),
            Query::AdapterTemperature => Ok(adapter_temperature.clone()),
            Query::NvmeHealth => Ok(nvme.clone()),
        }
    });

    assert_eq!(
        calls,
        [
            "connection",
            "capacity",
            "device temperature",
            "adapter temperature",
            "NVMe health"
        ]
    );
    assert_eq!(device.capacity_bytes, Some(1_000_000));
    assert_eq!(device.bus, Some(StorageBus::Usb));
    assert_eq!(device.location, StorageLocation::External);
    assert_eq!(device.device_temperature_celsius, Some(42));
    assert_eq!(device.controller_temperature_celsius, Some(55));
    assert_eq!(device.nvme_health, Some(parse_nvme_health(&nvme).unwrap()));
    assert!(device.has_readings());
}

#[test]
fn nvme_health_preserves_warning_flags_and_endurance_above_one_hundred() {
    let health = parse_nvme_health(&nvme_response()).unwrap();

    assert_eq!(health.critical_warning, 0b0000_0101);
    assert_eq!(health.temperature_celsius, Some(27));
    assert_eq!(health.available_spare_percent, Some(97));
    assert_eq!(health.available_spare_threshold_percent, Some(10));
    assert_eq!(health.percentage_used, 125);
    assert_eq!(health.media_errors, Some(9));
    assert_eq!(health.power_on_hours, Some(12));
}

#[test]
fn storage_inventory_keeps_each_reading_with_its_ordinal_device() {
    let interfaces = vec![
        (vec![1, 0], Some("Portable USB drive".to_string())),
        (vec![2, 0], Some("Disconnected USB drive".to_string())),
    ];
    let snapshot = collect_paths(interfaces, true, &mut |path, label| {
        (path[0] == 1).then(|| StorageDevice {
            label,
            handle_opened: true,
            capacity_bytes: Some(1_000),
            device_temperature_celsius: Some(42),
            ..StorageDevice::default()
        })
    });

    assert_eq!(snapshot.availability, StorageAvailability::Partial);
    assert_eq!(snapshot.devices[0].label, "Drive 1");
    assert_eq!(
        snapshot.devices[0].model.as_deref(),
        Some("Portable USB drive")
    );
    assert_eq!(snapshot.devices[0].device_temperature_celsius, Some(42));
    assert_eq!(snapshot.devices[1].label, "Drive 2");
    assert_eq!(
        snapshot.devices[1].model.as_deref(),
        Some("Disconnected USB drive")
    );
    assert!(!snapshot.devices[1].handle_opened);
    assert!(!snapshot.devices[1].has_readings());
}

// Positive tests
#[test]
fn storage_inventory_keeps_multiple_models_and_bus_classifications_separate() {
    let interfaces = vec![
        (vec![1, 0], Some("Internal NVMe drive".to_string())),
        (vec![2, 0], Some("Portable USB drive".to_string())),
    ];
    let snapshot = collect_paths(interfaces, true, &mut |path, label| {
        Some(StorageDevice {
            label,
            bus: Some(if path[0] == 1 {
                StorageBus::Nvme
            } else {
                StorageBus::Usb
            }),
            location: if path[0] == 1 {
                StorageLocation::Internal
            } else {
                StorageLocation::External
            },
            handle_opened: true,
            capacity_bytes: Some(4096),
            ..StorageDevice::default()
        })
    });

    assert_eq!(snapshot.availability, StorageAvailability::Available);
    assert_eq!(
        snapshot.devices[0].model.as_deref(),
        Some("Internal NVMe drive")
    );
    assert_eq!(snapshot.devices[0].bus, Some(StorageBus::Nvme));
    assert_eq!(snapshot.devices[0].location, StorageLocation::Internal);
    assert_eq!(
        snapshot.devices[1].model.as_deref(),
        Some("Portable USB drive")
    );
    assert_eq!(snapshot.devices[1].bus, Some(StorageBus::Usb));
    assert_eq!(snapshot.devices[1].location, StorageLocation::External);
}

#[test]
fn storage_inventory_distinguishes_empty_from_unavailable() {
    assert_eq!(
        collect_paths(Vec::new(), true, &mut |_, _| None).availability,
        StorageAvailability::NoDevices
    );
    assert_eq!(
        collect_paths(Vec::new(), false, &mut |_, _| None).availability,
        StorageAvailability::Unavailable
    );
}

#[test]
fn complete_enumeration_reports_available_devices_in_order() {
    let snapshot = collect_paths(
        vec![(vec![1, 0], None), (vec![2, 0], None)],
        true,
        &mut |path, label| {
            Some(StorageDevice {
                label,
                handle_opened: true,
                capacity_bytes: Some(u64::from(path[0]) * 4096),
                ..StorageDevice::default()
            })
        },
    );
    assert_eq!(snapshot.availability, StorageAvailability::Available);
    assert_eq!(snapshot.devices[0].label, "Drive 1");
    assert_eq!(snapshot.devices[0].capacity_bytes, Some(4096));
    assert_eq!(snapshot.devices[1].label, "Drive 2");
    assert_eq!(snapshot.devices[1].capacity_bytes, Some(8192));
}

#[test]
fn incomplete_enumeration_keeps_readable_devices_and_marks_the_snapshot_partial() {
    let snapshot = collect_paths(vec![(vec![1, 0], None)], false, &mut |_, label| {
        Some(StorageDevice {
            label,
            handle_opened: true,
            capacity_bytes: Some(4096),
            ..StorageDevice::default()
        })
    });

    assert_eq!(snapshot.availability, StorageAvailability::Partial);
    assert_eq!(snapshot.devices.len(), 1);
    assert!(snapshot.devices[0].has_readings());
}

#[test]
fn storage_inventory_caps_device_work_and_marks_truncation_partial() {
    let paths = vec![(vec![0], None); 65];
    let snapshot = collect_paths(paths, true, &mut |_, label| {
        Some(StorageDevice {
            label,
            handle_opened: true,
            ..StorageDevice::default()
        })
    });

    assert_eq!(snapshot.devices.len(), 64);
    assert_eq!(snapshot.availability, StorageAvailability::Partial);
}

#[test]
fn storage_inventory_accepts_exactly_the_device_limit() {
    let paths = vec![(vec![0], None); 64];
    let mut reads = 0;
    let snapshot = collect_paths(paths, true, &mut |_, label| {
        reads += 1;
        Some(StorageDevice {
            label,
            handle_opened: true,
            ..StorageDevice::default()
        })
    });
    assert_eq!(reads, 64);
    assert_eq!(snapshot.devices.len(), 64);
    assert_eq!(snapshot.availability, StorageAvailability::Available);
}

// Negative tests
#[test]
fn malformed_temperature_descriptors_and_unreported_values_stay_unavailable() {
    assert_eq!(parse_temperature(&[]), None);
    assert_eq!(parse_temperature(&temperature_response(&[151])), None);
    let mut no_sensors = temperature_response(&[40]);
    write_u16(&mut no_sensors, 12, 0);
    let mut too_many_sensors = temperature_response(&[40]);
    write_u16(&mut too_many_sensors, 12, u16::MAX);
    let mut old_version = temperature_response(&[40]);
    write_u32(&mut old_version, 0, 23);
    let mut short_size = temperature_response(&[40]);
    write_u32(&mut short_size, 4, 23);
    let mut oversized = temperature_response(&[40]);
    write_u32(&mut oversized, 4, u32::MAX);

    for malformed in [
        no_sensors,
        too_many_sensors,
        old_version,
        short_size,
        oversized,
    ] {
        assert_eq!(parse_temperature(&malformed), None);
    }
}

#[test]
fn rejects_malformed_nvme_descriptors_without_reading_outside_the_log() {
    let mut bad_version = nvme_response();
    write_u32(&mut bad_version, 0, 47);
    let mut short_descriptor = nvme_response();
    write_u32(&mut short_descriptor, 4, 47);
    let mut oversized_descriptor = nvme_response();
    write_u32(&mut oversized_descriptor, 4, u32::MAX);
    let mut wrong_protocol = nvme_response();
    write_u32(&mut wrong_protocol, 8, 2);
    let mut wrong_data_type = nvme_response();
    write_u32(&mut wrong_data_type, 12, 1);
    let mut wrong_log_page = nvme_response();
    write_u32(&mut wrong_log_page, 16, 1);
    let mut short_offset = nvme_response();
    write_u32(&mut short_offset, 24, 39);
    let mut short_log = nvme_response();
    write_u32(&mut short_log, 28, 511);
    let mut log_outside_buffer = nvme_response();
    write_u32(&mut log_outside_buffer, 24, 40);
    write_u32(&mut log_outside_buffer, 28, u32::MAX);

    for malformed in [
        &nvme_response()[..100],
        &bad_version,
        &short_descriptor,
        &oversized_descriptor,
        &wrong_protocol,
        &wrong_data_type,
        &wrong_log_page,
        &short_offset,
        &short_log,
        &log_outside_buffer,
    ] {
        assert_eq!(parse_nvme_health(malformed), None);
    }
}

#[test]
fn unavailable_nvme_fields_stay_optional_and_counters_are_not_truncated() {
    let mut invalid_fields = nvme_response();
    let log = &mut invalid_fields[48..];
    write_u16(log, 1, 0);
    log[3] = 101;
    log[4] = 255;
    log[128..144].fill(0);
    log[160..176].fill(0);
    let health = parse_nvme_health(&invalid_fields).unwrap();
    assert_eq!(health.temperature_celsius, None);
    assert_eq!(health.available_spare_percent, None);
    assert_eq!(health.available_spare_threshold_percent, None);
    assert_eq!(health.power_on_hours, Some(0));
    assert_eq!(health.media_errors, Some(0));

    let mut oversized_counter = [0; 16];
    oversized_counter[0] = 1;
    assert_eq!(parse_nvme_counter(&oversized_counter), Some(1));
    oversized_counter[15] = 1;
    assert_eq!(parse_nvme_counter(&oversized_counter), None);
    assert_eq!(parse_nvme_counter(&[0; 15]), None);
}

#[test]
fn invalid_capacity_queries_do_not_become_zero_readings_or_hide_other_results() {
    for data in [&[][..], &0i64.to_le_bytes()[..], &(-1i64).to_le_bytes()[..]] {
        let mut query = |kind| match kind {
            Query::Capacity => Ok(data.to_vec()),
            _ => Err(5),
        };
        let device = device_from_queries("Drive 1".into(), true, &mut query);
        assert_eq!(device.capacity_bytes, None);
        assert!(!device.has_readings());
    }

    let device = device_from_queries("Drive 1".into(), true, &mut |kind| match kind {
        Query::Connection => Err(5),
        Query::Capacity => Err(5),
        Query::DeviceTemperature => Ok(temperature_response(&[i16::MIN, 44])),
        Query::AdapterTemperature | Query::NvmeHealth => Err(5),
    });
    assert_eq!(device.capacity_bytes, None);
    assert_eq!(device.device_temperature_celsius, Some(44));
    assert_eq!(device.controller_temperature_celsius, None);
    assert!(device.has_readings());
}

// Negative tests
#[test]
fn storage_query_errors_are_preserved_and_oversized_results_are_rejected() {
    assert_eq!(
        query_device_with(Query::Capacity, |_, _, _, _, _| Err(5)),
        Err(5)
    );
    assert_eq!(
        query_device_with(Query::Capacity, |_, _, _, _, _| Ok(9)),
        Err(ERROR_INVALID_DATA)
    );
}

#[test]
fn native_disk_queries_on_the_null_device_do_not_fabricate_readings() {
    let disk = read_device(&crate::win::wide("NUL"), "Drive 1".into()).unwrap();
    assert!(disk.handle_opened);
    assert_eq!(disk.label, "Drive 1");
    assert!(!disk.has_readings());
}
