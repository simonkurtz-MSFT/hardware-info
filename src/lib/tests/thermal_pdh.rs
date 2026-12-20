use super::platform::{
    HIGH_PRECISION_PATH, KELVIN_PATH, PDH_SUCCESS, collect_array, select_counter,
};
use std::mem::size_of;
use windows_sys::Win32::System::Performance::{PDH_FMT_COUNTERVALUE_ITEM_W, PDH_MORE_DATA};

// Positive and negative: try the precision counter first and surface the
// fallback's status if neither counter is available.
#[test]
fn selects_the_first_available_counter_and_its_unit() {
    let mut paths = Vec::new();
    assert_eq!(
        select_counter(|path| {
            paths.push(path.to_owned());
            Ok(7)
        }),
        Ok((7, 1.0))
    );
    assert_eq!(paths, [HIGH_PRECISION_PATH]);
    paths.clear();
    assert_eq!(
        select_counter(|path| {
            paths.push(path.to_owned());
            if path == HIGH_PRECISION_PATH {
                Err(1)
            } else {
                Ok(9)
            }
        }),
        Ok((9, 10.0))
    );
    assert_eq!(paths, [HIGH_PRECISION_PATH, KELVIN_PATH]);
    assert_eq!(
        select_counter::<()>(|path| Err(if path == HIGH_PRECISION_PATH { 1 } else { 2 })),
        Err(2)
    );
}

// Positive: exercise the native two-call buffer contract without sampling
// the machine or inspecting anything returned by a real device.
#[test]
fn probes_then_provides_an_aligned_buffer() {
    let mut buffer = Vec::new();
    let mut calls = 0;
    let bytes = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() as u32;
    let count = collect_array(&mut buffer, |size, count, items| {
        calls += 1;
        if calls == 1 {
            assert!(items.is_null());
            assert_eq!(*size, 0);
            *size = bytes;
            PDH_MORE_DATA
        } else {
            assert!(!items.is_null() && items.is_aligned());
            assert_eq!(*size, bytes);
            *count = 1;
            PDH_SUCCESS
        }
    })
    .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(count, 1);
    assert_eq!(
        collect_array(&mut buffer, |_, _, items| {
            assert!(items.is_null());
            PDH_SUCCESS
        }),
        Ok(0)
    );
}

// Negative: errors at either call and impossible item counts must not be
// mistaken for valid data or dereferenced.
#[test]
fn rejects_failed_queries_and_counts_that_exceed_the_buffer() {
    let mut buffer = Vec::new();
    assert!(
        collect_array(&mut buffer, |_, _, items| {
            assert!(items.is_null(), "undersized probe must not be retried");
            PDH_MORE_DATA
        })
        .unwrap_err()
        .contains("too small")
    );
    assert!(
        collect_array(&mut buffer, |_, _, _| 5)
            .unwrap_err()
            .contains("0x00000005")
    );
    for (status, detail) in [
        (5, "0x00000005"),
        (PDH_SUCCESS, "exceeds the reported buffer size"),
    ] {
        let error = collect_array(&mut buffer, |size, count, items| {
            if items.is_null() {
                *size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() as u32;
                PDH_MORE_DATA
            } else {
                *count = 2;
                status
            }
        })
        .unwrap_err();
        assert!(error.contains(detail), "{error}");
    }
}
