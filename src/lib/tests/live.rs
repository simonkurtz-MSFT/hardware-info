use super::*;

#[test]
fn speed_scales_with_the_performance_percentage() {
    assert_eq!(effective_mhz(2400.0, 100.0), Some(2400));
    assert_eq!(effective_mhz(2400.0, 50.0), Some(1200));
    assert_eq!(effective_mhz(2400.0, 187.5), Some(4500), "boost");
}

// Negative tests
#[test]
fn implausible_speeds_read_as_absent() {
    assert_eq!(effective_mhz(0.0, 100.0), None);
    assert_eq!(effective_mhz(2400.0, 0.0), None);
    assert_eq!(effective_mhz(2400.0, f64::NAN), None);
    assert_eq!(effective_mhz(5000.0, 400.0), None);
}

// Positive tests
#[test]
fn reads_the_system_memory() {
    let reading = memory_use().expect("Windows reports memory use");
    assert!(reading.total_mb > 0);
    assert!(reading.used_mb <= reading.total_mb);
}

#[test]
fn a_clock_with_missing_counters_cannot_report_a_speed() {
    assert!(
        ProcessorClock::open_with(|query, path| {
            assert!(!query.is_null());
            assert!(matches!(path, FREQUENCY_PATH | PERFORMANCE_PATH));
            None
        })
        .is_none()
    );
}

#[test]
fn clock_speed_requires_successful_collection_and_both_counter_values() {
    use std::cell::Cell;

    // The query handle is real and is closed by the clock. These two sentinel
    // counter handles are consumed only by the supplied reader.
    let clock = ProcessorClock::open_with(|query, path| {
        Some(if path == FREQUENCY_PATH {
            query
        } else {
            null_mut()
        })
    })
    .expect("open an empty local PDH query");
    assert_eq!(
        clock.read_with(|_| 5, &|_| panic!("must not read after collection fails")),
        None
    );
    for (frequency, performance, expected_calls, expected) in [
        (None, Some(150.0), 1, None),
        (Some(2400.0), None, 2, None),
        (Some(2400.0), Some(150.0), 2, Some(3600)),
    ] {
        let calls = Cell::new(0);
        assert_eq!(
            clock.read_with(
                |query| {
                    assert!(!query.is_null());
                    PDH_SUCCESS
                },
                &|counter| {
                    calls.set(calls.get() + 1);
                    if counter.is_null() {
                        performance
                    } else {
                        frequency
                    }
                },
            ),
            expected
        );
        assert_eq!(calls.get(), expected_calls);
    }
}

#[test]
fn a_pdh_value_is_usable_only_when_the_operation_and_counter_both_succeed() {
    use windows_sys::Win32::System::Performance::PDH_CSTATUS_INVALID_DATA;

    assert!(valid_value(PDH_SUCCESS, PDH_CSTATUS_VALID_DATA));
    assert!(valid_value(PDH_SUCCESS, PDH_CSTATUS_NEW_DATA));
    assert!(!valid_value(PDH_SUCCESS, PDH_CSTATUS_INVALID_DATA));
    assert!(!valid_value(5, PDH_CSTATUS_VALID_DATA));
}
