#![allow(unsafe_code)]

use super::platform::{
    EnumerationStep, Port, Query, collect_ports, interface_path_with, read_port, read_port_with,
    read_port_with_open, system_power_source_with, terminated_path,
};
use super::*;
use std::ffi::c_void;
use std::fs::File;
use std::mem::size_of;
use std::os::windows::io::IntoRawHandle;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::SP_DEVICE_INTERFACE_DETAIL_DATA_W;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_SUCH_DEVICE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Power::{
    BATTERY_QUERY_INFORMATION, BATTERY_WAIT_STATUS, BatteryInformation, SYSTEM_POWER_STATUS,
};

fn info() -> BATTERY_INFORMATION {
    BATTERY_INFORMATION {
        DesignedCapacity: 50_000,
        FullChargedCapacity: 45_000,
        CycleCount: 123,
        ..Default::default()
    }
}

fn status(flags: u32, capacity: u32, rate: i32) -> BATTERY_STATUS {
    BATTERY_STATUS {
        PowerState: flags,
        Capacity: capacity,
        Voltage: u32::MAX,
        Rate: rate,
    }
}

fn fixture_battery() -> Battery {
    Battery {
        label: String::new(),
        charge_percent: Some(50),
        remaining_mwh: None,
        design_mwh: None,
        full_mwh: None,
        cycle_count: None,
        retention_percent: None,
        power_state: BatteryPowerState::Unknown,
        rate_mw: None,
        temperature_tenth_kelvin: None,
        estimated_minutes: None,
    }
}

// Positive tests
#[test]
fn charging_and_discharging_use_individual_capacities_and_signed_rates() {
    let charging = battery_from_readings(
        Some(&info()),
        Some(&status(BATTERY_CHARGING, 30_000, 15_000)),
    );
    assert_eq!(charging.charge_percent, Some(66));
    assert_eq!(charging.retention_percent, Some(90));
    assert_eq!(charging.power_state, BatteryPowerState::Charging);
    assert_eq!(charging.estimated_minutes, Some(60));
    let discharging = battery_from_readings(
        Some(&info()),
        Some(&status(BATTERY_DISCHARGING, 30_000, -10_000)),
    );
    assert_eq!(discharging.estimated_minutes, Some(180));
    assert_eq!(discharging.rate_mw, Some(-10_000));
    let charged = battery_from_readings(
        Some(&info()),
        Some(&status(BATTERY_POWER_ON_LINE, 45_000, 0)),
    );
    assert_eq!(charged.power_state, BatteryPowerState::Charged);
}

#[test]
fn system_power_status_reports_ac_or_battery_without_claiming_watts() {
    assert_eq!(
        system_power_source_with(|status| {
            status.ACLineStatus = 1;
            true
        }),
        Some(PowerSource::Ac)
    );
    assert_eq!(
        system_power_source_with(|status| {
            status.ACLineStatus = 0;
            true
        }),
        Some(PowerSource::Battery)
    );
}

#[test]
fn time_estimates_include_only_the_supported_minute_and_week_range() {
    assert_eq!(
        estimate_minutes(BatteryPowerState::Charging, Some(99), Some(100), Some(60)),
        Some(1)
    );
    assert_eq!(
        estimate_minutes(BatteryPowerState::Charging, Some(100), Some(100), Some(60)),
        None
    );
    assert_eq!(
        estimate_minutes(BatteryPowerState::Charging, Some(0), Some(10_080), Some(60)),
        Some(10_080)
    );
    assert_eq!(
        estimate_minutes(BatteryPowerState::Charging, Some(0), Some(10_081), Some(60)),
        None
    );
    assert_eq!(
        estimate_minutes(BatteryPowerState::Discharging, Some(1), None, Some(-60)),
        Some(1)
    );
}

#[test]
fn relative_capacities_allow_ratios_without_claiming_physical_units() {
    let relative = BATTERY_INFORMATION {
        Capabilities: BATTERY_CAPACITY_RELATIVE,
        ..info()
    };
    let battery = battery_from_readings(
        Some(&relative),
        Some(&status(BATTERY_CHARGING, 30_000, 1000)),
    );
    assert_eq!(battery.charge_percent, Some(66));
    assert_eq!(battery.retention_percent, Some(90));
    assert_eq!(battery.remaining_mwh, None);
    assert_eq!(battery.design_mwh, None);
    assert_eq!(battery.rate_mw, None);
    assert_eq!(battery.estimated_minutes, None);
}

#[test]
fn battery_request_buffers_follow_the_windows_contract() {
    let mut calls = Vec::new();
    let mut control = |kind: Query,
                       input: *const c_void,
                       input_len: u32,
                       output: *mut c_void,
                       output_len: u32| {
        calls.push(kind);
        match kind {
            Query::Tag => {
                assert_eq!(input_len as usize, size_of::<u32>());
                assert_eq!(output_len as usize, size_of::<u32>());
                // SAFETY: query supplied aligned u32 input and output buffers of the checked sizes.
                unsafe {
                    assert_eq!(*input.cast::<u32>(), 0);
                    output.cast::<u32>().write(77);
                }
            }
            Query::Information => {
                assert_eq!(input_len as usize, size_of::<BATTERY_QUERY_INFORMATION>());
                assert_eq!(output_len as usize, size_of::<BATTERY_INFORMATION>());
                // SAFETY: query supplied the checked, initialized structure and writable output.
                unsafe {
                    let request = &*input.cast::<BATTERY_QUERY_INFORMATION>();
                    assert_eq!(
                        (request.BatteryTag, request.InformationLevel, request.AtRate),
                        (77, BatteryInformation, 0)
                    );
                    output.cast::<BATTERY_INFORMATION>().write(info());
                }
            }
            Query::Status => {
                assert_eq!(input_len as usize, size_of::<BATTERY_WAIT_STATUS>());
                assert_eq!(output_len as usize, size_of::<BATTERY_STATUS>());
                // SAFETY: query supplied the checked, initialized structure and writable output.
                unsafe {
                    let request = &*input.cast::<BATTERY_WAIT_STATUS>();
                    assert_eq!((request.BatteryTag, request.Timeout), (77, 0));
                    output.cast::<BATTERY_STATUS>().write(status(
                        BATTERY_DISCHARGING,
                        30_000,
                        -10_000,
                    ));
                }
            }
        }
        Ok(output_len)
    };
    let Port::Present(battery, false) = read_port_with(&mut control) else {
        panic!("expected a complete battery")
    };
    assert_eq!(battery.charge_percent, Some(66));
    assert_eq!(calls, [Query::Tag, Query::Information, Query::Status]);
}

#[test]
fn battery_inventory_skips_empty_ports_and_labels_confirmed_batteries_in_order() {
    let snapshot = collect_ports(
        |index| match index {
            0 => EnumerationStep::Path(vec![1, 0]),
            1 => EnumerationStep::Path(vec![2, 0]),
            _ => EnumerationStep::End,
        },
        |path| {
            if path[0] == 1 {
                Port::Empty
            } else {
                Port::Present(fixture_battery(), false)
            }
        },
    );

    assert_eq!(snapshot.availability, BatteryAvailability::Available);
    assert_eq!(snapshot.batteries.len(), 1);
    assert_eq!(snapshot.batteries[0].label, "Battery 1");
    assert_eq!(snapshot.batteries[0].charge_percent, Some(50));
    assert_eq!(snapshot.charger_watts, None);
}

#[test]
fn device_path_preserves_the_terminator_for_the_windows_open_call() {
    assert_eq!(terminated_path(&[65, 66, 0, 67]), Some(vec![65, 66, 0]));
}

#[test]
fn setupapi_detail_fill_has_the_required_header_and_keeps_one_terminated_path() {
    const HEADER: usize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
    const OFFSET: usize = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
    let path = [65u16, 66, 0, 67];
    let required_size = (OFFSET + size_of::<[u16; 4]>()).max(HEADER) as u32;
    let actual = interface_path_with(&mut |detail, size, required| {
        if detail.is_null() {
            assert_eq!(size, 0);
            *required = required_size;
            return 0;
        }
        assert_eq!(size, required_size);
        // SAFETY: the seam provides an aligned writable buffer of the checked
        // size and initializes cbSize before calling the fill operation.
        unsafe {
            assert_eq!((*detail).cbSize, HEADER as u32);
            detail
                .cast::<u8>()
                .add(OFFSET)
                .cast::<u16>()
                .copy_from_nonoverlapping(path.as_ptr(), path.len());
        }
        1
    });
    assert_eq!(actual, Some(vec![65, 66, 0]));
}

// Negative tests
#[test]
fn setupapi_detail_rejects_unusable_sizes_and_failed_or_growing_fills() {
    let header = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
    for invalid in [0, header - 1, 65_537] {
        assert_eq!(
            interface_path_with(&mut |detail, size, required| {
                assert!(detail.is_null(), "invalid probes must not be retried");
                assert_eq!(size, 0);
                *required = invalid;
                0
            }),
            None
        );
    }
    for status in [0, 1] {
        assert_eq!(
            interface_path_with(&mut |detail, size, required| {
                if detail.is_null() {
                    *required = header;
                    return 0;
                }
                assert_eq!(size, header);
                *required = size + 2;
                status
            }),
            None
        );
    }
}

#[test]
fn native_battery_query_on_the_null_device_reports_unavailable() {
    assert!(matches!(
        read_port(&crate::win::wide("NUL")),
        Port::Unavailable
    ));
}

#[test]
fn empty_denied_stale_and_truncated_responses_are_distinct() {
    let mut empty =
        |_: Query, _: *const c_void, _: u32, _: *mut c_void, _: u32| Err(ERROR_FILE_NOT_FOUND);
    assert!(matches!(read_port_with(&mut empty), Port::Empty));
    let mut denied =
        |_: Query, _: *const c_void, _: u32, _: *mut c_void, _: u32| Err(ERROR_ACCESS_DENIED);
    assert!(matches!(read_port_with(&mut denied), Port::Unavailable));
    let mut truncated = |_: Query, _: *const c_void, _: u32, _: *mut c_void, _: u32| Ok(0);
    assert!(matches!(read_port_with(&mut truncated), Port::Unavailable));
    let mut stale = |kind: Query, _: *const c_void, _: u32, output: *mut c_void, _: u32| {
        if kind == Query::Tag {
            // SAFETY: the tag query supplies a writable u32 output.
            unsafe { output.cast::<u32>().write(77) };
            Ok(size_of::<u32>() as u32)
        } else {
            Err(ERROR_NO_SUCH_DEVICE)
        }
    };
    assert!(matches!(read_port_with(&mut stale), Port::Unavailable));
}

// Negative tests
#[test]
fn invalid_capacity_sentinels_do_not_become_measurements() {
    let info = BATTERY_INFORMATION {
        DesignedCapacity: 0,
        FullChargedCapacity: u32::MAX,
        CycleCount: u32::MAX,
        ..Default::default()
    };
    let status = status(BATTERY_POWER_ON_LINE, u32::MAX, i32::MIN);
    let battery = battery_from_readings(Some(&info), Some(&status));

    assert_eq!(battery.design_mwh, None);
    assert_eq!(battery.full_mwh, None);
    assert_eq!(battery.remaining_mwh, None);
    assert_eq!(battery.charge_percent, None);
    assert_eq!(battery.cycle_count, None);
    assert_eq!(battery.rate_mw, None);
    assert_eq!(battery.power_state, BatteryPowerState::Unknown);
    assert_eq!(battery.estimated_minutes, None);
}

#[test]
fn failed_or_unknown_system_power_status_is_unavailable() {
    assert_eq!(
        system_power_source_with(|_: &mut SYSTEM_POWER_STATUS| false),
        None
    );
    assert_eq!(
        system_power_source_with(|status| {
            status.ACLineStatus = 255;
            true
        }),
        None
    );
}

#[test]
fn zero_tag_is_empty_and_failed_information_keeps_the_current_status() {
    let mut no_battery =
        |kind: Query, _: *const c_void, _: u32, output: *mut c_void, output_len: u32| {
            assert_eq!(kind, Query::Tag);
            // SAFETY: the tag query supplies a writable u32 output of the checked size.
            unsafe { output.cast::<u32>().write(0) };
            Ok(output_len)
        };
    assert!(matches!(read_port_with(&mut no_battery), Port::Empty));

    let mut partial =
        |kind: Query, _: *const c_void, _: u32, output: *mut c_void, output_len: u32| match kind {
            Query::Tag => {
                // SAFETY: the tag query supplies a writable u32 output of the checked size.
                unsafe { output.cast::<u32>().write(77) };
                Ok(output_len)
            }
            Query::Information => Err(ERROR_ACCESS_DENIED),
            Query::Status => {
                // SAFETY: the status query supplies a writable BATTERY_STATUS output of the checked size.
                unsafe {
                    output.cast::<BATTERY_STATUS>().write(status(
                        BATTERY_DISCHARGING,
                        30_000,
                        -10_000,
                    ))
                };
                Ok(output_len)
            }
        };
    let Port::Present(battery, incomplete) = read_port_with(&mut partial) else {
        panic!("a failed static query must preserve a valid current status")
    };
    assert!(incomplete);
    assert_eq!(battery.power_state, BatteryPowerState::Discharging);
    assert_eq!(battery.charge_percent, None);
    assert_eq!(battery.rate_mw, None);
}

#[test]
fn failed_or_invalid_enumeration_preserves_partial_battery_results() {
    let snapshot = collect_ports(
        |index| match index {
            0 => EnumerationStep::InvalidInterface,
            1 => EnumerationStep::Path(vec![1, 0]),
            2 => EnumerationStep::Path(vec![2, 0]),
            _ => EnumerationStep::Failed,
        },
        |path| {
            if path[0] == 1 {
                Port::Present(fixture_battery(), true)
            } else {
                Port::Unavailable
            }
        },
    );

    assert_eq!(snapshot.availability, BatteryAvailability::Partial);
    assert_eq!(snapshot.batteries.len(), 1);
    assert_eq!(snapshot.batteries[0].label, "Battery 1");
}

#[test]
fn empty_and_failed_inventories_do_not_claim_the_same_availability() {
    let empty = collect_ports(
        |index| match index {
            0 => EnumerationStep::Path(vec![1, 0]),
            _ => EnumerationStep::End,
        },
        |_| Port::Empty,
    );
    assert_eq!(empty.availability, BatteryAvailability::NoBattery);
    assert!(empty.batteries.is_empty());

    for step in [EnumerationStep::Failed, EnumerationStep::InvalidInterface] {
        let mut step = Some(step);
        let failed = collect_ports(
            |_| step.take().unwrap_or(EnumerationStep::End),
            |_| panic!("no battery path was returned"),
        );
        assert_eq!(failed.availability, BatteryAvailability::Unavailable);
        assert!(failed.batteries.is_empty());
    }
}

#[test]
fn stale_status_invalidates_a_tag_even_when_information_succeeded() {
    let mut control =
        |kind: Query, _: *const c_void, _: u32, output: *mut c_void, output_len: u32| {
            match kind {
                Query::Tag => {
                    // SAFETY: the tag query provides a writable u32 output buffer.
                    unsafe { output.cast::<u32>().write(77) };
                }
                Query::Information => {
                    // SAFETY: the information query provides a writable BATTERY_INFORMATION buffer.
                    unsafe { output.cast::<BATTERY_INFORMATION>().write(info()) };
                }
                Query::Status => return Err(ERROR_NO_SUCH_DEVICE),
            }
            Ok(output_len)
        };
    assert!(matches!(read_port_with(&mut control), Port::Unavailable));
}

// Positive tests
#[test]
fn battery_port_open_and_ioctl_boundaries_use_mocked_handles() {
    let path = [65, 0];
    let mut calls = Vec::new();
    let result = read_port_with_open(
        &path,
        |actual, flags| {
            assert_eq!(actual, path);
            assert_eq!(flags, 0);
            File::open("NUL")
                .expect("open the Windows null device")
                .into_raw_handle()
        },
        |handle, kind, _, _, output, output_len| {
            assert!(!handle.is_null());
            calls.push(kind);
            assert_eq!(kind, Query::Tag);
            // SAFETY: the mocked tag query receives a writable u32 output buffer.
            unsafe { output.cast::<u32>().write(0) };
            Ok(output_len)
        },
    );
    assert!(matches!(result, Port::Empty));
    assert_eq!(calls, [Query::Tag]);
}

// Negative tests
#[test]
fn battery_port_open_rejects_unterminated_paths_and_failed_handles() {
    let path = [65, 0];
    let unterminated = read_port_with_open(
        &[65],
        |_, _| panic!("an unterminated path must not be opened"),
        |_, _, _, _, _, _| panic!("an unopened port must not be queried"),
    );
    assert!(matches!(unterminated, Port::Unavailable));

    let failed_open = read_port_with_open(
        &path,
        |_, _| INVALID_HANDLE_VALUE,
        |_, _, _, _, _, _| panic!("a failed open must not be queried"),
    );
    assert!(matches!(failed_open, Port::Unavailable));
    let null = read_port_with_open(
        &path,
        |_, _| std::ptr::null_mut(),
        |_, _, _, _, _, _| panic!("a null handle must not be queried"),
    );
    assert!(matches!(null, Port::Unavailable));
}

#[test]
fn failed_status_keeps_static_fields_and_later_queries_can_recover() {
    let fail_status = std::cell::Cell::new(true);
    let mut control =
        |kind: Query, _: *const c_void, _: u32, output: *mut c_void, output_len: u32| {
            match kind {
                Query::Tag => {
                    // SAFETY: the tag query supplies a writable u32 output.
                    unsafe { output.cast::<u32>().write(77) };
                }
                Query::Information => {
                    // SAFETY: the information query supplies a writable BATTERY_INFORMATION output.
                    unsafe { output.cast::<BATTERY_INFORMATION>().write(info()) };
                }
                Query::Status if fail_status.get() => return Err(ERROR_ACCESS_DENIED),
                Query::Status => {
                    // SAFETY: the status query supplies a writable BATTERY_STATUS output.
                    unsafe {
                        output.cast::<BATTERY_STATUS>().write(status(
                            BATTERY_DISCHARGING,
                            30_000,
                            -10_000,
                        ))
                    };
                }
            }
            Ok(output_len)
        };
    let Port::Present(partial, true) = read_port_with(&mut control) else {
        panic!("a denied status must preserve the confirmed battery")
    };
    assert_eq!(partial.design_mwh, Some(50_000));
    assert_eq!(partial.charge_percent, None);
    fail_status.set(false);
    assert!(matches!(
        read_port_with(&mut control),
        Port::Present(_, false)
    ));
}

#[test]
fn missing_inconsistent_and_unknown_values_are_not_fabricated() {
    let missing = battery_from_readings(None, Some(&status(BATTERY_CHARGING, 42, 1000)));
    assert_eq!(missing.charge_percent, None);
    assert_eq!(missing.remaining_mwh, None);
    assert_eq!(missing.rate_mw, None);
    let contradictory = battery_from_readings(
        Some(&info()),
        Some(&status(
            BATTERY_CHARGING | BATTERY_DISCHARGING,
            50_000,
            i32::MIN,
        )),
    );
    assert_eq!(contradictory.charge_percent, None);
    assert_eq!(contradictory.power_state, BatteryPowerState::Unknown);
    assert_eq!(contradictory.estimated_minutes, None);
    let zero = BATTERY_INFORMATION {
        CycleCount: 0,
        ..info()
    };
    assert_eq!(battery_from_readings(Some(&zero), None).cycle_count, None);
    assert_eq!(
        estimate_minutes(
            BatteryPowerState::Charging,
            Some(100),
            Some(200),
            Some(-100)
        ),
        None
    );
    assert_eq!(
        estimate_minutes(
            BatteryPowerState::Discharging,
            Some(100),
            Some(200),
            Some(0)
        ),
        None
    );
    assert_eq!(
        estimate_minutes(BatteryPowerState::Charging, Some(101), Some(100), Some(1)),
        None
    );
    assert_eq!(
        estimate_minutes(
            BatteryPowerState::Discharging,
            Some(100_000),
            None,
            Some(-1)
        ),
        None
    );
    assert_eq!(
        estimate_minutes(
            BatteryPowerState::Discharging,
            Some(200),
            Some(100),
            Some(-50)
        ),
        None
    );
    assert_eq!(terminated_path(&[65, 66]), None);
    assert_eq!(terminated_path(&[0]), None);
}
