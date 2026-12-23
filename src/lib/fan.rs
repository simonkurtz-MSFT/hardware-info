//! Fan speed, read from standard ACPI fan devices (`PNP0C0B`) by evaluating
//! their read-only `_FST` (fan status) method.
//!
//! Windows has no general fan-speed API, so this only reports speeds on
//! systems whose firmware implements `_FST` with a real RPM. The sampler
//! tries the Surface Serial Hub separately when ACPI provides no speed.

/// Parsed result of the ACPI `_FST` method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanStatus {
    pub revision: u32,
    pub control: u32,
    /// Revolutions per minute; `None` when the firmware reports "unknown".
    pub rpm: Option<u32>,
}

const ARGUMENT_INTEGER: u16 = 0;
const ARGUMENT_PACKAGE: u16 = 3;
const ARGUMENT_PACKAGE_EX: u16 = 4;
/// Size of the `ACPI_EVAL_OUTPUT_BUFFER` header: Signature, Length, Count.
const OUTPUT_HEADER_LEN: usize = 12;
/// ACPI defines 0xFFFFFFFF as "speed unknown" for `_FST`.
const SPEED_UNKNOWN: u64 = 0xFFFF_FFFF;

fn read_u16(buf: &[u8], offset: usize) -> Option<u16> {
    let bytes = buf.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let bytes = buf.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Reads one `ACPI_METHOD_ARGUMENT` integer at `offset`, returning its value
/// and the offset of the next argument. Values may be 4 or 8 bytes wide.
fn read_integer(buf: &[u8], offset: usize) -> Option<(u64, usize)> {
    if read_u16(buf, offset)? != ARGUMENT_INTEGER {
        return None;
    }
    let data_len = usize::from(read_u16(buf, offset + 2)?);
    let data = buf.get(offset + 4..offset.checked_add(4)?.checked_add(data_len)?)?;
    let value = match data_len {
        4 => u64::from(u32::from_le_bytes(data.try_into().ok()?)),
        8 => u64::from_le_bytes(data.try_into().ok()?),
        _ => return None,
    };
    Some((value, offset + 4 + data_len))
}

/// Parses the output buffer of `IOCTL_ACPI_EVAL_METHOD` for `_FST`, which the
/// ACPI specification defines as a package of three integers:
/// `{ Revision, Control, Speed }`. Returns `None` for anything malformed.
pub fn parse_fst(buf: &[u8]) -> Option<FanStatus> {
    let count = read_u32(buf, 8)?;
    if count == 0 {
        return None;
    }

    let package_type = read_u16(buf, OUTPUT_HEADER_LEN)?;
    if package_type != ARGUMENT_PACKAGE && package_type != ARGUMENT_PACKAGE_EX {
        return None;
    }
    let package_len = usize::from(read_u16(buf, OUTPUT_HEADER_LEN + 2)?);
    let start = OUTPUT_HEADER_LEN + 4;
    let end = start.checked_add(package_len)?;
    let package = buf.get(start..end)?;

    let (revision, next) = read_integer(package, 0)?;
    let (control, next) = read_integer(package, next)?;
    let (speed, _) = read_integer(package, next)?;

    Some(FanStatus {
        revision: u32::try_from(revision).ok()?,
        control: u32::try_from(control).ok()?,
        rpm: if speed == SPEED_UNKNOWN || speed == u64::MAX {
            None
        } else {
            Some(u32::try_from(speed).ok()?)
        },
    })
}

#[cfg(windows)]
pub use platform::AcpiFans;
#[cfg(windows)]
pub(crate) use platform::{device_paths, device_paths_with, open_read_only};

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_NO_MORE_ITEMS, GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::core::GUID;

    use super::parse_fst;
    use crate::model::Fan;

    /// `GUID_DEVICE_FAN`: the interface class registered by ACPI fan devices.
    const GUID_DEVICE_FAN: GUID = GUID {
        data1: 0x05ec_d13d,
        data2: 0x81da,
        data3: 0x4a2a,
        data4: [0x8a, 0x4c, 0x52, 0x4f, 0x23, 0xdd, 0x4d, 0xc9],
    };

    /// `CTL_CODE(FILE_DEVICE_ACPI, 0, METHOD_BUFFERED, FILE_READ_ACCESS)`.
    const IOCTL_ACPI_EVAL_METHOD: u32 = 0x0032_4000;
    /// `ACPI_EVAL_INPUT_BUFFER_SIGNATURE`, the multi-character constant 'BIFT'.
    const EVAL_INPUT_SIGNATURE: u32 = 0x4249_4654;
    const OUTPUT_CAPACITY: usize = 256;

    struct FanDevice {
        label: String,
        /// Read-only handle, or `INVALID_HANDLE_VALUE` if it could not be opened.
        handle: HANDLE,
    }

    /// The ACPI fan devices present on this machine.
    pub struct AcpiFans {
        devices: Vec<FanDevice>,
    }

    impl AcpiFans {
        /// Enumerates fan devices once. Failures simply yield no devices.
        pub fn open() -> Self {
            let (paths, _) = device_paths(&GUID_DEVICE_FAN);
            Self::open_paths(paths)
        }

        pub(super) fn open_paths(paths: Vec<Vec<u16>>) -> Self {
            let devices = paths
                .into_iter()
                .enumerate()
                .map(|(index, path)| FanDevice {
                    label: format!("ACPI fan {}", index + 1),
                    handle: open_read_only(&path, 0),
                })
                .collect();
            Self { devices }
        }

        pub fn read(&self) -> Vec<Fan> {
            self.devices
                .iter()
                .map(|device| Fan {
                    label: device.label.clone(),
                    rpm: evaluate_fst(device.handle).and_then(|status| status.rpm),
                })
                .collect()
        }
    }

    impl Drop for FanDevice {
        fn drop(&mut self) {
            if self.handle != INVALID_HANDLE_VALUE {
                // SAFETY: the handle is owned by this device and closed once.
                unsafe { CloseHandle(self.handle) };
            }
        }
    }

    pub(crate) fn open_read_only(path: &[u16], flags: u32) -> HANDLE {
        assert_eq!(path.last(), Some(&0));
        // SAFETY: `path` is NUL-terminated and outlives the call.
        unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                flags,
                null_mut(),
            )
        }
    }

    fn evaluate_fst(handle: HANDLE) -> Option<super::FanStatus> {
        evaluate_fst_with(handle, &|handle, input, output, returned| {
            // SAFETY: both buffers are valid for the sizes passed, and the call is
            // synchronous (no OVERLAPPED).
            unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_ACPI_EVAL_METHOD,
                    input.as_ptr().cast(),
                    input.len() as u32,
                    output.as_mut_ptr().cast(),
                    output.len() as u32,
                    returned,
                    null_mut(),
                )
            }
        })
    }

    type EvaluateFst<'a> =
        dyn Fn(HANDLE, &[u8; 8], &mut [u8; OUTPUT_CAPACITY], &mut u32) -> i32 + 'a;

    pub(super) fn evaluate_fst_with(
        handle: HANDLE,
        control: &EvaluateFst<'_>,
    ) -> Option<super::FanStatus> {
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut input = [0u8; 8];
        input[..4].copy_from_slice(&EVAL_INPUT_SIGNATURE.to_le_bytes());
        input[4..].copy_from_slice(b"_FST");

        let mut output = [0u8; OUTPUT_CAPACITY];
        let mut returned: u32 = 0;
        let ok = control(handle, &input, &mut output, &mut returned);
        if ok == 0 {
            return None;
        }
        parse_fst(output.get(..returned as usize)?)
    }

    /// Returns present device paths and whether the list is complete. ACPI can
    /// use a partial list; the Surface reader requires a unique interface.
    pub(crate) fn device_paths(class: &GUID) -> (Vec<Vec<u16>>, bool) {
        let (devices, complete) = device_paths_with(class, |_, _| ());
        (
            devices.into_iter().map(|(path, ())| path).collect(),
            complete,
        )
    }

    /// Returns present interface paths with caller-selected properties while
    /// the device information set is still available.
    pub(crate) fn device_paths_with<T>(
        class: &GUID,
        mut inspect: impl FnMut(isize, &SP_DEVINFO_DATA) -> T,
    ) -> (Vec<(Vec<u16>, T)>, bool) {
        // SAFETY: the GUID outlives the call; null enumerator and parent window
        // select all devices.
        let set = unsafe {
            SetupDiGetClassDevsW(
                class,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if set == INVALID_HANDLE_VALUE as isize {
            return (Vec::new(), false);
        }

        let result = collect_device_interfaces(&mut |index| {
            let mut data = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            // SAFETY: `set` is a live device information set.
            let found =
                unsafe { SetupDiEnumDeviceInterfaces(set, null(), class, index, &mut data) };
            if found == 0 {
                // SAFETY: read the enumeration error immediately on the same thread.
                return Err(unsafe { GetLastError() });
            }
            Ok(interface_path(set, &data).map(|(path, device)| {
                let properties = inspect(set, &device);
                (path, properties)
            }))
        });

        // SAFETY: `set` is owned here and not used afterwards.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        result
    }

    type NextInterfaceWithProperties<'a, T> =
        dyn FnMut(u32) -> Result<Option<(Vec<u16>, T)>, u32> + 'a;

    pub(super) fn collect_device_interfaces<T>(
        next: &mut NextInterfaceWithProperties<'_, T>,
    ) -> (Vec<(Vec<u16>, T)>, bool) {
        let mut devices = Vec::new();
        let mut complete = true;
        for index in 0..=u32::MAX {
            match next(index) {
                Ok(Some(device)) => devices.push(device),
                Ok(None) => complete = false,
                Err(error) => return (devices, complete && error == ERROR_NO_MORE_ITEMS),
            }
        }
        (devices, false)
    }

    fn interface_path(
        set: isize,
        data: &SP_DEVICE_INTERFACE_DATA,
    ) -> Option<(Vec<u16>, SP_DEVINFO_DATA)> {
        let mut required: u32 = 0;
        // SAFETY: a null buffer of size 0 only queries the required size.
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(set, data, null_mut(), 0, &mut required, null_mut())
        };
        if (required as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
            return None;
        }

        // u32 elements give the 4-byte alignment the struct needs.
        let mut buffer = vec![0u32; (required as usize).div_ceil(4)];
        let detail = buffer
            .as_mut_ptr()
            .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        // SAFETY: this plain output structure is zero-initialized before its
        // required size is set and passed to SetupAPI.
        let mut device: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        device.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        // SAFETY: the buffer holds at least `required` bytes and is aligned.
        unsafe { (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        // SAFETY: `detail` points to a buffer of `required` bytes.
        let ok = unsafe {
            SetupDiGetDeviceInterfaceDetailW(set, data, detail, required, null_mut(), &mut device)
        };
        if ok == 0 {
            return None;
        }

        // SAFETY: on success DevicePath is a NUL-terminated string inside the
        // buffer; read it through a pointer to avoid slicing past the
        // one-element array declared by the struct.
        let path_ptr = unsafe { std::ptr::addr_of!((*detail).DevicePath).cast::<u16>() };
        // SAFETY: as above; the string ends inside the allocation.
        let text = unsafe { crate::win::string_from_wide_ptr(path_ptr) };
        Some((crate::win::wide(&text), device))
    }
}

#[cfg(test)]
#[path = "tests/fan.rs"]
mod tests;
