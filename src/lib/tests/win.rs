use super::*;

// Positive tests: the Windows boundary requests only formatting preferences.
#[test]
fn regional_settings_are_read_in_order_and_applied() {
    let mut seen = Vec::new();
    let numbers = load_number_format(|kind| {
        seen.push(kind);
        Ok(match kind {
            LOCALE_STHOUSAND => ".",
            LOCALE_SDECIMAL => ",",
            LOCALE_SGROUPING => "3;0",
            _ => panic!("unexpected locale field"),
        }
        .into())
    })
    .unwrap();
    assert_eq!(seen, [LOCALE_STHOUSAND, LOCALE_SDECIMAL, LOCALE_SGROUPING]);
    assert_eq!(numbers.integer(12_345), "12.345");
}

// Negative tests: denied and malformed OS values propagate instead of silently
// selecting a different locale.
#[test]
fn regional_settings_fail_on_os_errors_or_invalid_grouping() {
    assert_eq!(load_number_format(|_| Err(5)), Err(5));
    assert_eq!(
        load_number_format(|kind| Ok(match kind {
            LOCALE_SGROUPING => "3;;0",
            LOCALE_STHOUSAND => ",",
            _ => ".",
        }
        .into())),
        Err(ERROR_INVALID_DATA)
    );
}

#[test]
fn a_missing_registry_key_supplies_neither_a_string_nor_a_dword() {
    let missing = r"SOFTWARE\Hardware Info Unit Test\Missing Registry Key";
    assert_eq!(local_machine_string(missing, "Fixture"), None);
    assert_eq!(local_machine_dword(missing, "Fixture"), None);
}

// Positive tests
#[test]
fn wide_round_trips_through_a_pointer() {
    let encoded = wide("Thermal °C");
    // SAFETY: `encoded` is NUL-terminated and alive.
    let decoded = unsafe { string_from_wide_ptr(encoded.as_ptr()) };
    assert_eq!(decoded, "Thermal °C");
}

// Negative tests
#[test]
fn null_pointer_reads_as_empty() {
    // SAFETY: null is explicitly allowed.
    let decoded = unsafe { string_from_wide_ptr(std::ptr::null()) };
    assert_eq!(decoded, "");
}

#[test]
fn buffer_stops_at_the_first_nul() {
    let buf = [b'a' as u16, b'b' as u16, 0, b'c' as u16];
    assert_eq!(string_from_wide_buf(&buf), "ab");
}

#[test]
fn a_full_wide_buffer_is_decoded_without_a_terminator() {
    assert_eq!(string_from_wide_buf(&[0x0041, 0x03A9]), "A\u{3a9}");
}
