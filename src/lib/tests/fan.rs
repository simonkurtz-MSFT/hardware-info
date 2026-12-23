use super::*;

fn integer(value: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&ARGUMENT_INTEGER.to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&value.to_le_bytes());
    bytes
}

fn integer64(value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&ARGUMENT_INTEGER.to_le_bytes());
    bytes.extend_from_slice(&8u16.to_le_bytes());
    bytes.extend_from_slice(&value.to_le_bytes());
    bytes
}

fn output(package_type: u16, elements: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = elements.concat();
    let mut buf = Vec::new();
    buf.extend_from_slice(&0x424F_4654u32.to_le_bytes());
    buf.extend_from_slice(&((OUTPUT_HEADER_LEN + 4 + body.len()) as u32).to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&package_type.to_le_bytes());
    buf.extend_from_slice(&(body.len() as u16).to_le_bytes());
    buf.extend_from_slice(&body);
    buf
}

// Positive tests
#[test]
fn parses_a_reported_speed() {
    let buf = output(
        ARGUMENT_PACKAGE,
        &[integer(0), integer(0x40), integer(3200)],
    );
    assert_eq!(
        parse_fst(&buf),
        Some(FanStatus {
            revision: 0,
            control: 0x40,
            rpm: Some(3200)
        })
    );
}

// Negative tests
#[test]
fn treats_the_unknown_sentinel_as_no_speed() {
    let buf = output(
        ARGUMENT_PACKAGE,
        &[integer(0), integer(0), integer(0xFFFF_FFFF)],
    );
    assert_eq!(parse_fst(&buf).map(|s| s.rpm), Some(None));
}

// Positive tests
#[test]
fn accepts_wide_integers_and_extended_packages() {
    let buf = output(
        ARGUMENT_PACKAGE_EX,
        &[integer64(0), integer64(1), integer64(0xFFFF_FFFF_FFFF_FFFF)],
    );
    assert_eq!(parse_fst(&buf).map(|s| s.rpm), Some(None));

    let buf = output(
        ARGUMENT_PACKAGE,
        &[integer64(0), integer64(0), integer64(1500)],
    );
    assert_eq!(parse_fst(&buf).and_then(|s| s.rpm), Some(1500));
}

// Negative tests
#[test]
fn rejects_empty_truncated_and_misshapen_buffers() {
    assert_eq!(parse_fst(&[]), None);

    let good = output(ARGUMENT_PACKAGE, &[integer(0), integer(0), integer(1200)]);
    for cut in 0..good.len() {
        assert_eq!(parse_fst(&good[..cut]), None, "truncated at {cut}");
    }

    let two = output(ARGUMENT_PACKAGE, &[integer(0), integer(0)]);
    assert_eq!(parse_fst(&two), None, "package is missing the speed");

    let not_a_package = output(ARGUMENT_INTEGER, &[integer(0), integer(0), integer(1)]);
    assert_eq!(parse_fst(&not_a_package), None);

    let mut zero_count = good.clone();
    zero_count[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(parse_fst(&zero_count), None);
}

#[test]
fn rejects_a_package_length_that_overruns_the_buffer() {
    let mut buf = output(ARGUMENT_PACKAGE, &[integer(0), integer(0), integer(1200)]);
    buf[14..16].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(parse_fst(&buf), None);
}

#[test]
fn rejects_invalid_integer_encodings_and_values_that_do_not_fit() {
    let mut wrong_type = integer(1200);
    wrong_type[..2].copy_from_slice(&ARGUMENT_PACKAGE.to_le_bytes());
    let wrong_width = [0, 0, 2, 0, 0, 0].to_vec();
    let out_of_range = integer64(u64::from(u32::MAX) + 1);
    for speed in [wrong_type, wrong_width, out_of_range.clone()] {
        assert_eq!(
            parse_fst(&output(ARGUMENT_PACKAGE, &[integer(0), integer(0), speed])),
            None
        );
    }
    for fields in [
        [out_of_range.clone(), integer(0), integer(1200)],
        [integer(0), out_of_range, integer(1200)],
    ] {
        assert_eq!(parse_fst(&output(ARGUMENT_PACKAGE, &fields)), None);
    }
}

#[cfg(windows)]
#[test]
fn acpi_fans_keep_unavailable_rows_for_devices_that_cannot_return_a_reading() {
    use crate::win::wide;

    let fans = AcpiFans::open_paths(vec![wide("NUL"), wide(r"\\?\FixtureInvalidDevice")]);
    let readings = fans.read();
    assert_eq!(
        readings
            .iter()
            .map(|fan| (fan.label.as_str(), fan.rpm))
            .collect::<Vec<_>>(),
        [("ACPI fan 1", None), ("ACPI fan 2", None)]
    );
}

#[cfg(windows)]
#[test]
fn acpi_query_reads_only_the_returned_fst_bytes() {
    use super::platform::evaluate_fst_with;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;

    let fixture = std::fs::File::open("NUL").expect("open Windows null device");
    let handle = fixture.as_raw_handle();
    let data = output(ARGUMENT_PACKAGE, &[integer(0), integer(0), integer(1800)]);
    for (returned, expected) in [
        (data.len() as u32, Some(1800)),
        (u32::MAX, None),
        (12, None),
    ] {
        let result = evaluate_fst_with(handle, &|actual, input, buffer, size| {
            assert_eq!(actual, handle);
            assert_eq!(input, b"TFIB_FST");
            buffer[..data.len()].copy_from_slice(&data);
            *size = returned;
            1
        });
        assert_eq!(result.and_then(|value| value.rpm), expected);
    }
    assert_eq!(evaluate_fst_with(handle, &|_, _, _, _| 0), None);
    assert_eq!(
        evaluate_fst_with(INVALID_HANDLE_VALUE, &|_, _, _, _| panic!("invalid handle")),
        None
    );
}

// Positive tests
#[cfg(windows)]
#[test]
fn a_complete_device_inventory_preserves_each_path_in_order() {
    use super::platform::collect_device_interfaces;
    use windows_sys::Win32::Foundation::ERROR_NO_MORE_ITEMS;

    let (devices, complete) = collect_device_interfaces(&mut |index| match index {
        0 => Ok(Some((vec![65, 0], Some("internal")))),
        1 => Ok(Some((vec![66, 0], None))),
        2 => Err(ERROR_NO_MORE_ITEMS),
        _ => panic!("enumeration already completed"),
    });
    assert!(complete);
    assert_eq!(
        devices,
        [(vec![65, 0], Some("internal")), (vec![66, 0], None)]
    );
}

// Negative tests
#[cfg(windows)]
#[test]
fn malformed_paths_and_enumeration_errors_cannot_produce_a_complete_list() {
    use super::platform::collect_device_interfaces;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NO_MORE_ITEMS};

    for (first, end) in [
        (None, ERROR_NO_MORE_ITEMS),
        (Some((vec![65, 0], None)), ERROR_ACCESS_DENIED),
    ] {
        let (devices, complete) = collect_device_interfaces(&mut |index| match index {
            0 => Ok(first.clone()),
            1 => Ok(Some((vec![66, 0], Some("external")))),
            2 => Err(end),
            _ => panic!("enumeration must stop on error"),
        });
        assert!(!complete);
        assert_eq!(devices.len(), 1 + usize::from(first.is_some()));
        assert_eq!(devices.last(), Some(&(vec![66, 0], Some("external"))));
    }
}
