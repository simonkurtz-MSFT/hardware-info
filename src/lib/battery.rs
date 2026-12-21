//! Read-only battery inventory and live readings from Windows.

use crate::model::{Battery, BatteryPowerState};

#[derive(Default)]
pub struct BatterySnapshot {
    pub batteries: Vec<Battery>,
    pub charger_watts: Option<u32>,
}

fn valid_percent(value: u32) -> Option<u32> {
    (value <= 100).then_some(value)
}

fn valid_capacity(value: u32) -> Option<u32> {
    (value > 0 && value != u32::MAX).then_some(value)
}

fn power_state(
    charging: bool,
    discharging: bool,
    online: bool,
    charge: Option<u32>,
) -> BatteryPowerState {
    if charging {
        BatteryPowerState::Charging
    } else if discharging {
        BatteryPowerState::Discharging
    } else if online && charge == Some(100) {
        BatteryPowerState::Charged
    } else {
        BatteryPowerState::Unknown
    }
}

fn retention_percent(design: u32, full: u32) -> Option<u32> {
    if design == 0 || full == 0 {
        return None;
    }
    if full > design {
        return None;
    }
    valid_percent((u64::from(full) * 100 / u64::from(design)) as u32)
}

fn estimate_minutes(
    state: BatteryPowerState,
    remaining_mwh: Option<u32>,
    full_mwh: Option<u32>,
    rate_mw: Option<i32>,
) -> Option<u32> {
    let remaining = remaining_mwh?;
    let rate = rate_mw?;
    let (capacity_delta, magnitude) = match state {
        BatteryPowerState::Charging => {
            let full = full_mwh?;
            (full.checked_sub(remaining)?, rate.unsigned_abs())
        }
        BatteryPowerState::Discharging => (remaining, rate.unsigned_abs()),
        _ => return None,
    };
    if capacity_delta == 0 && state == BatteryPowerState::Charging {
        return Some(0);
    }
    let magnitude = magnitude as u64;
    if magnitude == 0 || magnitude > 1_000_000 {
        return None;
    }
    u32::try_from((u64::from(capacity_delta) * 60 / magnitude).min(7 * 24 * 60)).ok()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::{offset_of, size_of};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Power::{
        BATTERY_CAPACITY_RELATIVE, BATTERY_CHARGING, BATTERY_DISCHARGING, BATTERY_INFORMATION,
        BATTERY_POWER_ON_LINE, BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_TAG_INVALID,
        BatteryEstimatedTime, BatteryInformation, BatteryTemperature, GetSystemPowerStatus,
        IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
        SYSTEM_POWER_STATUS,
    };
    use windows_sys::core::GUID;

    use super::{BatterySnapshot, estimate_minutes, valid_capacity, valid_percent};
    use crate::model::{Battery, BatteryPowerState};

    /// GUID_DEVCLASS_BATTERY.
    const CLASS_BATTERY: GUID = GUID {
        data1: 0x72631e54,
        data2: 0x78a4,
        data3: 0x11d0,
        data4: [0xbc, 0xf7, 0x00, 0xaa, 0x00, 0xb7, 0xb3, 0x2a],
    };

    pub fn read() -> BatterySnapshot {
        let mut system_charge = None;
        // SAFETY: status is a valid output buffer for the kernel32 call.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: status is a valid writable output buffer.
        if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
            system_charge = valid_percent(u32::from(status.BatteryLifePercent));
            if status.BatteryLifePercent == 255 {
                system_charge = None;
            }
        }

        // SAFETY: the GUID and null enumerator/parent outlive the call.
        let set = unsafe {
            SetupDiGetClassDevsW(
                &CLASS_BATTERY,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if set == -1 {
            return BatterySnapshot::default();
        }

        let mut batteries = Vec::new();
        let mut index = 0;
        loop {
            // SAFETY: the interface data is plain and receives its required size.
            let mut interface: SP_DEVICE_INTERFACE_DATA = unsafe { std::mem::zeroed() };
            interface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            // SAFETY: set is valid and interface is a correctly sized output.
            if unsafe {
                SetupDiEnumDeviceInterfaces(set, null(), &CLASS_BATTERY, index, &mut interface)
            } == 0
            {
                break;
            }
            index += 1;

            let mut required = 0u32;
            // SAFETY: the first call only queries the required detail size.
            unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &interface,
                    null_mut(),
                    0,
                    &mut required,
                    null_mut(),
                )
            };
            if required < size_of::<u32>() as u32 {
                continue;
            }
            let mut detail = vec![0u8; required as usize];
            // SAFETY: detail points to a writable required-size buffer.
            unsafe {
                (&mut *detail
                    .as_mut_ptr()
                    .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>())
                    .cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32
            };
            // SAFETY: set/interface identify this port and detail is the required size.
            if unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &interface,
                    detail.as_mut_ptr().cast(),
                    required,
                    &mut required,
                    null_mut(),
                )
            } == 0
            {
                continue;
            }
            let path_offset = offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
            let path = device_path(detail.as_ptr(), required, path_offset);
            if let Some(path) = path
                && let Some(mut battery) = read_port(path.as_slice(), system_charge)
            {
                battery.label = format!("Battery {}", batteries.len() + 1);
                batteries.push(battery);
            }
        }

        // SAFETY: set came from SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        BatterySnapshot {
            batteries,
            charger_watts: None,
        }
    }

    fn device_path(detail: *const u8, size: u32, offset: usize) -> Option<Vec<u16>> {
        if size as usize <= offset {
            return None;
        }
        let units = (size as usize - offset) / 2;
        // SAFETY: detail is a valid buffer of `size` bytes and offset is the
        // exact start of DevicePath in the Windows structure.
        let path = unsafe { std::slice::from_raw_parts(detail.add(offset).cast::<u16>(), units) };
        let end = path.iter().position(|&unit| unit == 0).unwrap_or(units);
        (!path.is_empty() && end > 0).then(|| path[..end].to_vec())
    }

    fn read_port(path: &[u16], system_charge: Option<u32>) -> Option<Battery> {
        // SAFETY: path is a NUL-terminated UTF-16 buffer owned by this call.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut tag = BATTERY_TAG_INVALID;
        let mut returned = 0u32;
        // SAFETY: handle is live and tag/output size are valid for this IOCTL.
        let tag_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_TAG,
                null(),
                0,
                (&raw mut tag).cast(),
                size_of::<u32>() as u32,
                &mut returned,
                null_mut(),
            )
        } != 0
            && tag != BATTERY_TAG_INVALID;
        if !tag_ok {
            // SAFETY: handle came from CreateFileW and is closed exactly once.
            unsafe { CloseHandle(handle) };
            return None;
        }

        let mut info_query = BATTERY_QUERY_INFORMATION {
            BatteryTag: tag,
            InformationLevel: BatteryInformation,
            AtRate: 0,
        };
        // SAFETY: handle/tag/query/output describe valid IOCTL buffers.
        let mut info: BATTERY_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: handle, input and output are live and have the exact declared sizes.
        let info_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_INFORMATION,
                (&raw mut info_query).cast(),
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                (&raw mut info).cast(),
                size_of::<BATTERY_INFORMATION>() as u32,
                &mut returned,
                null_mut(),
            )
        } != 0;
        if !info_ok {
            // SAFETY: handle came from CreateFileW and is closed exactly once.
            unsafe { CloseHandle(handle) };
            return None;
        }

        // SAFETY: handle/tag/status buffer describe valid IOCTL buffers.
        let mut live: BATTERY_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: handle and output are live and have the exact declared size.
        let status_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_STATUS,
                null(),
                0,
                (&raw mut live).cast(),
                size_of::<BATTERY_STATUS>() as u32,
                &mut returned,
                null_mut(),
            )
        } != 0;
        if !status_ok {
            // SAFETY: handle came from CreateFileW and is closed exactly once.
            unsafe { CloseHandle(handle) };
            return None;
        }

        let relative = info.Capabilities & BATTERY_CAPACITY_RELATIVE != 0;
        let design = (!relative)
            .then(|| valid_capacity(info.DesignedCapacity))
            .flatten();
        let full = (!relative)
            .then(|| valid_capacity(info.FullChargedCapacity))
            .flatten();
        let remaining = (!relative).then(|| valid_capacity(live.Capacity)).flatten();
        let charge = if relative {
            match (
                valid_capacity(live.Capacity),
                valid_capacity(info.FullChargedCapacity),
            ) {
                (Some(remaining), Some(full)) if remaining <= full => {
                    valid_percent((u64::from(remaining) * 100 / u64::from(full)) as u32)
                }
                _ => system_charge,
            }
        } else {
            match (valid_capacity(live.Capacity), full) {
                (Some(remaining), Some(full)) if remaining <= full => {
                    valid_percent((u64::from(remaining) * 100 / u64::from(full)) as u32)
                }
                _ => system_charge,
            }
        };

        let power_state = super::power_state(
            live.PowerState & BATTERY_CHARGING != 0,
            live.PowerState & BATTERY_DISCHARGING != 0,
            live.PowerState & BATTERY_POWER_ON_LINE != 0,
            charge,
        );

        let rate = (live.Rate != i32::MIN)
            .then_some(live.Rate)
            .filter(|&rate| rate != i32::MAX && rate != i32::MIN);
        let rate_mw = if relative { None } else { rate };
        let derived_estimate = estimate_minutes(power_state, remaining, full, rate_mw);

        let mut temperature_query = BATTERY_QUERY_INFORMATION {
            BatteryTag: tag,
            InformationLevel: BatteryTemperature,
            AtRate: 0,
        };
        let mut temperature = 0u32;
        // SAFETY: handle/tag/query/output describe valid optional temperature IOCTL buffers.
        let temperature_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_INFORMATION,
                (&raw mut temperature_query).cast(),
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                (&raw mut temperature).cast(),
                size_of::<u32>() as u32,
                &mut returned,
                null_mut(),
            )
        } != 0;
        if !temperature_ok {
            temperature = 0;
        }
        let temperature_tenth_kelvin = (1_000..=1_500)
            .contains(&temperature)
            .then_some(temperature);

        let estimated_minutes = if !relative && power_state == BatteryPowerState::Discharging {
            query_estimated_time(handle, tag, live.Rate)
                .ok()
                .map(|seconds| seconds / 60)
                .filter(|&minutes| minutes > 0)
                .or(derived_estimate)
        } else {
            derived_estimate
        };

        // SAFETY: handle came from CreateFileW and is closed exactly once.
        unsafe { CloseHandle(handle) };

        let retention_percent = match (design, full) {
            (Some(design), Some(full)) => super::retention_percent(design, full),
            _ if relative => super::retention_percent(
                valid_capacity(info.DesignedCapacity).unwrap_or(0),
                valid_capacity(info.FullChargedCapacity).unwrap_or(0),
            ),
            _ => None,
        };
        let cycle_count = (info.CycleCount <= 100_000).then_some(info.CycleCount);

        Some(Battery {
            label: String::new(),
            charge_percent: charge,
            remaining_mwh: remaining,
            design_mwh: design,
            full_mwh: full,
            cycle_count,
            retention_percent,
            power_state,
            rate_mw,
            temperature_tenth_kelvin,
            estimated_minutes,
        })
    }

    fn query_estimated_time(handle: HANDLE, tag: u32, rate: i32) -> Result<u32, ()> {
        if rate == i32::MIN || rate.abs() == 0 {
            return Err(());
        }
        let mut query = BATTERY_QUERY_INFORMATION {
            BatteryTag: tag,
            InformationLevel: BatteryEstimatedTime,
            AtRate: rate.unsigned_abs(),
        };
        let mut seconds = u32::MAX;
        let mut returned = 0u32;
        // SAFETY: handle, query and output describe valid IOCTL buffers.
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_INFORMATION,
                (&raw mut query).cast(),
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                (&raw mut seconds).cast(),
                size_of::<u32>() as u32,
                &mut returned,
                null_mut(),
            )
        } != 0;
        (ok && seconds != u32::MAX).then_some(seconds).ok_or(())
    }
}

#[cfg(windows)]
pub use platform::read;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_retention_is_capped_at_a_percentage() {
        assert_eq!(retention_percent(5000, 4200), Some(84));
        assert_eq!(retention_percent(5000, 6000), None);
    }

    #[test]
    fn negative_retention_rejects_invalid_or_zero_values() {
        assert_eq!(retention_percent(0, 4200), None);
        assert_eq!(retention_percent(5000, 0), None);
        assert_eq!(retention_percent(5000, u32::MAX), None);
    }

    #[test]
    fn synthetic_power_states_cover_charging_charged_and_discharging() {
        assert_eq!(
            power_state(true, false, true, Some(60)),
            BatteryPowerState::Charging,
        );
        assert_eq!(
            power_state(false, false, true, Some(100)),
            BatteryPowerState::Charged,
        );
        assert_eq!(
            power_state(false, true, false, Some(40)),
            BatteryPowerState::Discharging,
        );
    }

    #[test]
    fn synthetic_power_state_is_unknown_when_windows_flags_are_inconsistent() {
        assert_eq!(
            power_state(false, false, true, Some(40)),
            BatteryPowerState::Unknown,
        );
        assert_eq!(
            power_state(false, false, false, None),
            BatteryPowerState::Unknown,
        );
    }

    #[test]
    fn estimates_apply_only_to_consistent_supported_readings() {
        assert_eq!(
            estimate_minutes(
                BatteryPowerState::Charging,
                Some(4200),
                Some(5000),
                Some(800),
            ),
            Some(60),
        );
        assert_eq!(
            estimate_minutes(
                BatteryPowerState::Discharging,
                Some(4200),
                Some(5000),
                Some(-800),
            ),
            Some(315),
        );
    }

    #[test]
    fn estimates_reject_unknown_states_and_implausible_rates() {
        assert_eq!(
            estimate_minutes(
                BatteryPowerState::Unknown,
                Some(4200),
                Some(5000),
                Some(800)
            ),
            None,
        );
        assert_eq!(
            estimate_minutes(BatteryPowerState::Charging, Some(4200), Some(5000), Some(0),),
            None,
        );
        assert_eq!(
            estimate_minutes(
                BatteryPowerState::Charging,
                Some(5001),
                Some(5000),
                Some(800),
            ),
            None,
        );
    }
}
