use super::platform::{
    HIGH_PRECISION_PATH, KELVIN_PATH, PDH_SUCCESS, ThermalZones, add_counter, collect_array,
    read_zones, select_counter,
};
use std::mem::size_of;
use windows_sys::Win32::System::Performance::{PDH_FMT_COUNTERVALUE_ITEM_W, PDH_MORE_DATA};

// Negative tests
#[test]
fn setup_failure_stops_before_counter_registration() {
    let error = ThermalZones::open_with(|| Err(5), |_, _| panic!("no query was opened"))
        .err()
        .unwrap();
    assert_eq!(error, "PdhOpenQuery failed (0x00000005)");
}

#[test]
fn failed_registration_reports_the_fallback_status() {
    use std::cell::Cell;

    let opened = Cell::new(std::ptr::null_mut());
    let error = ThermalZones::open_with(
        || {
            let query = ThermalZones::open_query()?;
            opened.set(query);
            Ok(query)
        },
        |query, path| {
            assert_eq!(query, opened.get());
            assert!(add_counter(query, r"\Fixture Object Does Not Exist\Fixture Counter").is_err());
            Err(if path == HIGH_PRECISION_PATH { 1 } else { 2 })
        },
    )
    .err()
    .unwrap();
    assert_eq!(error, "thermal zone counters unavailable (0x00000002)");
}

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
    let count = collect_array(&mut buffer, &mut |size, count, items| {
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
        collect_array(&mut buffer, &mut |_, _, items| {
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
        collect_array(&mut buffer, &mut |_, _, items| {
            assert!(items.is_null(), "undersized probe must not be retried");
            PDH_MORE_DATA
        })
        .unwrap_err()
        .contains("too small")
    );
    assert!(
        collect_array(&mut buffer, &mut |_, _, _| 5)
            .unwrap_err()
            .contains("0x00000005")
    );
    for (status, detail) in [
        (5, "0x00000005"),
        (PDH_SUCCESS, "exceeds the reported buffer size"),
    ] {
        let error = collect_array(&mut buffer, &mut |size, count, items| {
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

#[test]
fn skips_unavailable_items_and_converts_both_valid_statuses() {
    use crate::win::wide;
    use windows_sys::Win32::System::Performance::{PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA};

    let mut first = wide("First");
    let mut second = wide("Second");
    let items = [
        (first.as_mut_ptr(), PDH_CSTATUS_VALID_DATA, 298.0),
        (std::ptr::null_mut(), 5, 999.0),
        (second.as_mut_ptr(), PDH_CSTATUS_NEW_DATA, 303.0),
    ]
    .map(|(name, status, value)| {
        let mut item = PDH_FMT_COUNTERVALUE_ITEM_W {
            szName: name,
            ..Default::default()
        };
        item.FmtValue.CStatus = status;
        item.FmtValue.Anonymous.doubleValue = value;
        item
    });
    let bytes = std::mem::size_of_val(&items) as u32;
    // SAFETY: the fill copies three initialized double items into the sized
    // array. The names remain live, and null is allowed by the name reader.
    let result = unsafe {
        read_zones(
            &mut Vec::new(),
            10.0,
            &|| PDH_SUCCESS,
            &mut |size, count, out| {
                if out.is_null() {
                    *size = bytes;
                    return PDH_MORE_DATA;
                }
                assert_eq!(*size, bytes);
                out.copy_from_nonoverlapping(items.as_ptr(), items.len());
                *count = items.len() as u32;
                PDH_SUCCESS
            },
        )
    };
    assert_eq!(
        result,
        Ok(vec![
            ("First".to_owned(), 2980.0),
            ("Second".to_owned(), 3030.0)
        ])
    );
}

#[test]
fn distinguishes_failed_collection_from_no_items() {
    let mut buffer = Vec::new();
    // SAFETY: neither fixture reports items to read.
    unsafe {
        assert_eq!(
            read_zones(&mut buffer, 1.0, &|| 5, &mut |_, _, _| panic!(
                "collection failed"
            )),
            Err("PdhCollectQueryData failed (0x00000005)".into())
        );
        assert_eq!(
            read_zones(&mut buffer, 1.0, &|| PDH_SUCCESS, &mut |_, _, out| {
                assert!(out.is_null());
                PDH_SUCCESS
            }),
            Ok(Vec::new())
        );
    }
}
