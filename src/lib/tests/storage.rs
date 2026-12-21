use super::*;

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

// Positive tests
#[test]
fn storage_temperature_uses_the_first_plausible_reported_sensor() {
    assert_eq!(
        parse_temperature(&temperature_response(&[i16::MIN, 52])),
        Some(52)
    );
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
    let paths = vec![vec![1, 0], vec![2, 0]];
    let snapshot = collect_paths(paths, true, |path, label| {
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
    assert_eq!(snapshot.devices[0].device_temperature_celsius, Some(42));
    assert_eq!(snapshot.devices[1].label, "Drive 2");
    assert!(!snapshot.devices[1].handle_opened);
    assert!(!snapshot.devices[1].has_readings());
}

#[test]
fn storage_inventory_distinguishes_empty_from_unavailable() {
    assert_eq!(
        collect_paths(Vec::new(), true, |_, _| None).availability,
        StorageAvailability::NoDevices
    );
    assert_eq!(
        collect_paths(Vec::new(), false, |_, _| None).availability,
        StorageAvailability::Unavailable
    );
}

#[test]
fn storage_inventory_caps_device_work_and_marks_truncation_partial() {
    let paths = vec![vec![0]; 65];
    let snapshot = collect_paths(paths, true, |_, label| {
        Some(StorageDevice {
            label,
            handle_opened: true,
            ..StorageDevice::default()
        })
    });

    assert_eq!(snapshot.devices.len(), 64);
    assert_eq!(snapshot.availability, StorageAvailability::Partial);
}

// Negative tests
#[test]
fn malformed_temperature_descriptors_and_unreported_values_stay_unavailable() {
    assert_eq!(parse_temperature(&[]), None);
    assert_eq!(parse_temperature(&temperature_response(&[151])), None);
    let mut malformed = temperature_response(&[40]);
    write_u16(&mut malformed, 12, u16::MAX);
    assert_eq!(parse_temperature(&malformed), None);
}

#[test]
fn malformed_or_oversized_nvme_counters_are_not_truncated() {
    assert_eq!(parse_nvme_health(&nvme_response()[..100]), None);
    let mut malformed = nvme_response();
    write_u32(&mut malformed, 24, u32::MAX);
    assert_eq!(parse_nvme_health(&malformed), None);
    let mut malformed = nvme_response();
    write_u32(&mut malformed, 28, u32::MAX);
    assert_eq!(parse_nvme_health(&malformed), None);

    let mut counter = [0; 16];
    counter[0] = 1;
    assert_eq!(parse_nvme_counter(&counter), Some(1));
    counter[15] = 1;
    assert_eq!(parse_nvme_counter(&counter), None);
}

#[test]
fn failed_or_invalid_capacity_queries_do_not_become_zero_readings() {
    for data in [&[][..], &0i64.to_le_bytes()[..], &(-1i64).to_le_bytes()[..]] {
        let mut query = |kind| match kind {
            Query::Capacity => Ok(data.to_vec()),
            _ => Err(5),
        };
        let device = device_from_queries("Drive 1".into(), true, &mut query);
        assert_eq!(device.capacity_bytes, None);
        assert!(!device.has_readings());
    }
}
