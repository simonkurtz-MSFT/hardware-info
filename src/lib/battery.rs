//! Read-only Windows battery-class enumeration and battery readings.
//!
//! A port is not necessarily a battery. A fresh tag is obtained on every
//! sample; failed or stale queries remain unavailable and are retried on the
//! next sample. No device paths or battery identifiers are retained.

use crate::model::{Battery, BatteryAvailability, BatteryPowerState, PowerSource};
use windows_sys::Win32::System::Power::{
    BATTERY_CAPACITY_RELATIVE, BATTERY_CHARGING, BATTERY_DISCHARGING, BATTERY_INFORMATION,
    BATTERY_POWER_ON_LINE, BATTERY_STATUS,
};

/// Battery inventory from one local sampling pass.
#[derive(Default)]
pub struct BatterySnapshot {
    /// Batteries whose presence was confirmed by a valid current tag.
    pub batteries: Vec<Battery>,
    /// Whether enumeration and the required queries completed.
    pub availability: BatteryAvailability,
    /// System-wide AC or battery source reported by Windows.
    pub power_source: Option<PowerSource>,
    /// Charger power, if reported by a supported source. Currently unavailable.
    pub charger_watts: Option<u32>,
}

fn positive_capacity(value: u32) -> Option<u32> {
    (value > 0 && value != u32::MAX).then_some(value)
}

fn power_state(flags: u32, charge: Option<u32>) -> BatteryPowerState {
    let charging = flags & BATTERY_CHARGING != 0;
    let discharging = flags & BATTERY_DISCHARGING != 0;
    let online = flags & BATTERY_POWER_ON_LINE != 0;
    match (charging, discharging, online) {
        (true, false, _) => BatteryPowerState::Charging,
        (false, true, false) => BatteryPowerState::Discharging,
        (false, false, true) if charge == Some(100) => BatteryPowerState::Charged,
        _ => BatteryPowerState::Unknown,
    }
}

fn estimate_minutes(
    state: BatteryPowerState,
    remaining: Option<u32>,
    full: Option<u32>,
    rate: Option<i32>,
) -> Option<u32> {
    let remaining = remaining?;
    let rate = rate?;
    if full.is_some_and(|full| remaining > full) {
        return None;
    }
    let delta = match state {
        BatteryPowerState::Charging if rate > 0 => full?.checked_sub(remaining)?,
        BatteryPowerState::Discharging if rate < 0 => remaining,
        _ => return None,
    };
    if delta == 0 {
        return None;
    }
    let minutes = u64::from(delta) * 60 / u64::from(rate.unsigned_abs());
    (1..=7 * 24 * 60)
        .contains(&minutes)
        .then_some(minutes as u32)
}

fn battery_from_readings(
    info: Option<&BATTERY_INFORMATION>,
    status: Option<&BATTERY_STATUS>,
) -> Battery {
    let relative = info.is_some_and(|info| info.Capabilities & BATTERY_CAPACITY_RELATIVE != 0);
    let design = info.and_then(|info| positive_capacity(info.DesignedCapacity));
    let full = info.and_then(|info| positive_capacity(info.FullChargedCapacity));
    let remaining =
        status.and_then(|status| (status.Capacity != u32::MAX).then_some(status.Capacity));
    let charge_percent = remaining.zip(full).and_then(|(remaining, full)| {
        (remaining <= full).then_some((u64::from(remaining) * 100 / u64::from(full)) as u32)
    });
    let retention_percent = design
        .zip(full)
        .and_then(|(design, full)| u32::try_from(u64::from(full) * 100 / u64::from(design)).ok());
    let power_state = status
        .map(|status| power_state(status.PowerState, charge_percent))
        .unwrap_or(BatteryPowerState::Unknown);
    let rate = if info.is_some() && !relative {
        status.and_then(|status| (status.Rate != i32::MIN).then_some(status.Rate))
    } else {
        None
    };
    let estimated_minutes = if info.is_some() && !relative {
        estimate_minutes(power_state, remaining, full, rate)
    } else {
        None
    };
    Battery {
        label: String::new(),
        charge_percent,
        remaining_mwh: if info.is_some() && !relative {
            remaining
        } else {
            None
        },
        design_mwh: if relative { None } else { design },
        full_mwh: if relative { None } else { full },
        cycle_count: info.and_then(|info| {
            (info.CycleCount != 0 && info.CycleCount != u32::MAX).then_some(info.CycleCount)
        }),
        retention_percent,
        power_state,
        rate_mw: rate,
        temperature_tenth_kelvin: None,
        estimated_minutes,
    }
}

#[allow(unsafe_code)]
mod platform {
    use std::ffi::c_void;
    use std::mem::{offset_of, size_of};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_INVALID_DATA, ERROR_NO_MORE_ITEMS,
        ERROR_NO_SUCH_DEVICE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Power::{
        BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS,
        BatteryInformation, GetSystemPowerStatus, IOCTL_BATTERY_QUERY_INFORMATION,
        IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG, SYSTEM_POWER_STATUS,
    };
    use windows_sys::core::GUID;

    use super::{BatteryAvailability, BatterySnapshot, battery_from_readings};
    use crate::model::{Battery, PowerSource};

    /// `GUID_DEVINTERFACE_BATTERY`, the battery-class port interface.
    const BATTERY_INTERFACE: GUID = GUID {
        data1: 0x7263_1e54,
        data2: 0x78a4,
        data3: 0x11d0,
        data4: [0xbc, 0xf7, 0x00, 0xaa, 0x00, 0xb7, 0xb3, 0x2a],
    };
    const MAX_DETAIL_BYTES: u32 = 65_536;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Query {
        Tag,
        Information,
        Status,
    }

    impl Query {
        fn code(self) -> u32 {
            match self {
                Self::Tag => IOCTL_BATTERY_QUERY_TAG,
                Self::Information => IOCTL_BATTERY_QUERY_INFORMATION,
                Self::Status => IOCTL_BATTERY_QUERY_STATUS,
            }
        }
    }

    type Control<'a> =
        dyn FnMut(Query, *const c_void, u32, *mut c_void, u32) -> Result<u32, u32> + 'a;

    fn query<I, O: Default>(control: &mut Control<'_>, kind: Query, input: &I) -> Result<O, u32> {
        let mut output = O::default();
        let length = control(
            kind,
            (input as *const I).cast(),
            size_of::<I>() as u32,
            (&raw mut output).cast(),
            size_of::<O>() as u32,
        )?;
        if length != size_of::<O>() as u32 {
            return Err(ERROR_INVALID_DATA);
        }
        Ok(output)
    }

    pub(super) enum Port {
        Empty,
        Unavailable,
        Present(Battery, bool),
    }

    pub(super) enum EnumerationStep {
        End,
        Failed,
        InvalidInterface,
        Path(Vec<u16>),
    }

    pub(super) fn collect_ports(
        mut next: impl FnMut(u32) -> EnumerationStep,
        mut read_port: impl FnMut(&[u16]) -> Port,
    ) -> BatterySnapshot {
        let mut batteries = Vec::new();
        let mut incomplete = false;
        let mut index = 0u32;
        loop {
            match next(index) {
                EnumerationStep::End => break,
                EnumerationStep::Failed => {
                    incomplete = true;
                    break;
                }
                EnumerationStep::InvalidInterface => incomplete = true,
                EnumerationStep::Path(path) => match read_port(&path) {
                    Port::Empty => {}
                    Port::Present(mut battery, partial) => {
                        battery.label = format!("Battery {}", batteries.len() + 1);
                        batteries.push(battery);
                        incomplete |= partial;
                    }
                    Port::Unavailable => incomplete = true,
                },
            }
            let Some(next_index) = index.checked_add(1) else {
                incomplete = true;
                break;
            };
            index = next_index;
        }
        let availability = match (batteries.is_empty(), incomplete) {
            (true, true) => BatteryAvailability::Unavailable,
            (true, false) => BatteryAvailability::NoBattery,
            (false, true) => BatteryAvailability::Partial,
            (false, false) => BatteryAvailability::Available,
        };
        BatterySnapshot {
            batteries,
            availability,
            power_source: None,
            charger_watts: None,
        }
    }

    pub(super) fn system_power_source_with(
        query: impl FnOnce(&mut SYSTEM_POWER_STATUS) -> bool,
    ) -> Option<PowerSource> {
        let mut status = SYSTEM_POWER_STATUS::default();
        if !query(&mut status) {
            return None;
        }
        match status.ACLineStatus {
            0 => Some(PowerSource::Battery),
            1 => Some(PowerSource::Ac),
            _ => None,
        }
    }

    fn system_power_source() -> Option<PowerSource> {
        system_power_source_with(|status| {
            // SAFETY: status points to a writable, properly aligned structure
            // that lives for the duration of this synchronous call.
            unsafe { GetSystemPowerStatus(status) != 0 }
        })
    }

    pub(super) fn read_port_with(control: &mut Control<'_>) -> Port {
        let tag: u32 = match query(control, Query::Tag, &0u32) {
            Ok(0) | Err(ERROR_FILE_NOT_FOUND) => return Port::Empty,
            Ok(tag) => tag,
            Err(_) => return Port::Unavailable,
        };
        let info_query = BATTERY_QUERY_INFORMATION {
            BatteryTag: tag,
            InformationLevel: BatteryInformation,
            AtRate: 0,
        };
        let wait = BATTERY_WAIT_STATUS {
            BatteryTag: tag,
            Timeout: 0,
            PowerState: 0,
            LowCapacity: 0,
            HighCapacity: 0,
        };
        let info: Result<BATTERY_INFORMATION, _> = query(control, Query::Information, &info_query);
        let status: Result<BATTERY_STATUS, _> = query(control, Query::Status, &wait);
        let stale = |error: &u32| matches!(*error, ERROR_FILE_NOT_FOUND | ERROR_NO_SUCH_DEVICE);
        if info.as_ref().err().is_some_and(stale) || status.as_ref().err().is_some_and(stale) {
            return Port::Unavailable;
        }
        let incomplete = info.is_err() || status.is_err();
        Port::Present(
            battery_from_readings(info.as_ref().ok(), status.as_ref().ok()),
            incomplete,
        )
    }

    pub(super) fn read_port_with_open(
        path: &[u16],
        open: impl FnOnce(&[u16], u32) -> HANDLE,
        mut control: impl FnMut(HANDLE, Query, *const c_void, u32, *mut c_void, u32) -> Result<u32, u32>,
    ) -> Port {
        if path.last() != Some(&0) {
            return Port::Unavailable;
        }
        let handle = open(path, 0);
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Port::Unavailable;
        }
        let mut query_control = |kind: Query,
                                 input: *const c_void,
                                 input_len: u32,
                                 output: *mut c_void,
                                 output_len: u32| {
            control(handle, kind, input, input_len, output, output_len)
        };
        let result = read_port_with(&mut query_control);
        // SAFETY: handle was successfully opened above and is closed exactly once.
        unsafe { CloseHandle(handle) };
        result
    }

    fn read_port(path: &[u16]) -> Port {
        read_port_with_open(
            path,
            crate::fan::open_read_only,
            |handle, kind, input, input_len, output, output_len| {
                let mut returned = 0;
                // SAFETY: query supplies live, properly aligned input and output buffers
                // with their exact sizes; the read-only handle remains open until the
                // synchronous call completes. Query permits only the three read IOCTLs.
                if unsafe {
                    DeviceIoControl(
                        handle,
                        kind.code(),
                        input,
                        input_len,
                        output,
                        output_len,
                        &mut returned,
                        null_mut(),
                    )
                } == 0
                {
                    // SAFETY: GetLastError has no preconditions and is read immediately.
                    Err(unsafe { GetLastError() })
                } else {
                    Ok(returned)
                }
            },
        )
    }

    pub(super) fn terminated_path(path: &[u16]) -> Option<Vec<u16>> {
        let end = path.iter().position(|&unit| unit == 0)?;
        (end > 0).then(|| path[..=end].to_vec())
    }

    fn interface_path(set: isize, interface: &SP_DEVICE_INTERFACE_DATA) -> Option<Vec<u16>> {
        let mut required = 0u32;
        // SAFETY: the live set and interface are valid; null detail requests its size.
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                set,
                interface,
                null_mut(),
                0,
                &mut required,
                null_mut(),
            )
        };
        if !(size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32..=MAX_DETAIL_BYTES)
            .contains(&required)
        {
            return None;
        }
        let size = required;
        // u32 storage provides the alignment required by the detail structure and UTF-16.
        let mut buffer = vec![0u32; (size as usize).div_ceil(size_of::<u32>())];
        let detail = buffer
            .as_mut_ptr()
            .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        // SAFETY: the buffer is aligned and at least the structure's size; cbSize
        // is the only field written before SetupAPI initializes the detail buffer.
        unsafe { (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        // SAFETY: set/interface remain live and detail points to `size` writable bytes.
        if unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                set,
                interface,
                detail,
                size,
                &mut required,
                null_mut(),
            )
        } == 0
            || required > size
        {
            return None;
        }
        let offset = offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
        let bytes = (size as usize).checked_sub(offset)?;
        // SAFETY: offset is the aligned UTF-16 DevicePath field, and the slice
        // stays within the allocated, initialized buffer for this function.
        let path = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<u8>().add(offset).cast::<u16>(),
                bytes / 2,
            )
        };
        terminated_path(path)
    }

    /// Reads each currently present port without retaining paths or tags.
    pub fn read() -> BatterySnapshot {
        let power_source = system_power_source();
        // SAFETY: the GUID lives through the call; null enumerator and parent are allowed.
        let set = unsafe {
            SetupDiGetClassDevsW(
                &BATTERY_INTERFACE,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if set == -1 {
            return BatterySnapshot {
                power_source,
                ..BatterySnapshot::default()
            };
        }
        let mut snapshot = collect_ports(
            |index| {
                let mut interface = SP_DEVICE_INTERFACE_DATA {
                    cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };
                // SAFETY: set is live and interface has the required size.
                if unsafe {
                    SetupDiEnumDeviceInterfaces(
                        set,
                        null(),
                        &BATTERY_INTERFACE,
                        index,
                        &mut interface,
                    )
                } == 0
                {
                    // SAFETY: GetLastError is read immediately after the failing call.
                    return if unsafe { GetLastError() } == ERROR_NO_MORE_ITEMS {
                        EnumerationStep::End
                    } else {
                        EnumerationStep::Failed
                    };
                }
                match interface_path(set, &interface) {
                    Some(path) => EnumerationStep::Path(path),
                    None => EnumerationStep::InvalidInterface,
                }
            },
            read_port,
        );
        snapshot.power_source = power_source;
        // SAFETY: set was successfully created and is destroyed exactly once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        snapshot
    }
}

pub use platform::read;

#[cfg(test)]
#[path = "tests/battery.rs"]
mod tests;
