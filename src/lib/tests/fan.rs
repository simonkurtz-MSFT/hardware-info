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
