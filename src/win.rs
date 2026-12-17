//! Small FFI helpers shared by the Windows-specific modules.
#![allow(unsafe_code)]

/// Encodes `text` as NUL-terminated UTF-16.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads a NUL-terminated UTF-16 string.
///
/// # Safety
/// `ptr` must be null or point to a readable, NUL-terminated UTF-16 string.
pub unsafe fn string_from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller guarantees the string is NUL-terminated.
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` elements were just read successfully.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Converts a NUL-terminated UTF-16 buffer into a `String`.
pub fn string_from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_round_trips_through_a_pointer() {
        let encoded = wide("Thermal °C");
        // SAFETY: `encoded` is NUL-terminated and alive.
        let decoded = unsafe { string_from_wide_ptr(encoded.as_ptr()) };
        assert_eq!(decoded, "Thermal °C");
    }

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
}
