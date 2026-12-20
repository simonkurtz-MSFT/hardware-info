use super::*;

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
