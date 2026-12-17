//! Static facts about the machine: device make and model, CPU, GPU and NPU
//! names, processor count, architecture.

use crate::model::Arch;

/// Maps a `PROCESSOR_ARCHITECTURE_*` code to [`Arch`].
pub fn arch_from_code(code: u16) -> Arch {
    match code {
        9 => Arch::X64,
        12 => Arch::Arm64,
        _ => Arch::Other,
    }
}

#[cfg(windows)]
pub use platform::detect;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_PRESENT, SP_DEVINFO_DATA, SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME,
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDeviceRegistryPropertyW,
    };
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows_sys::Win32::System::SystemInformation::{GetNativeSystemInfo, SYSTEM_INFO};
    use windows_sys::Win32::System::Threading::GetActiveProcessorCount;
    use windows_sys::core::GUID;

    use super::arch_from_code;
    use crate::device::{DeviceInfo, clean_adapter_names, clean_text};
    use crate::model::{Arch, SystemInfo};
    use crate::win::{string_from_wide_buf, wide};

    const ALL_PROCESSOR_GROUPS: u16 = 0xFFFF;

    /// `GUID_DEVCLASS_DISPLAY`: display adapters.
    const CLASS_DISPLAY: GUID = GUID {
        data1: 0x4d36_e968,
        data2: 0xe325,
        data3: 0x11ce,
        data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };

    /// `GUID_DEVCLASS_COMPUTEACCELERATOR`: compute accelerators, which is
    /// where Windows lists neural processing units.
    const CLASS_COMPUTE_ACCELERATOR: GUID = GUID {
        data1: 0xf01a_9d53,
        data2: 0x3ff6,
        data3: 0x48d2,
        data4: [0x9f, 0x97, 0xc8, 0xa7, 0x00, 0x4b, 0xe1, 0x0c],
    };

    const FIRMWARE_KEY: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";

    pub fn detect() -> SystemInfo {
        SystemInfo {
            device: device(),
            cpu_name: cpu_name().unwrap_or_else(|| "Unknown processor".to_string()),
            logical_processors: logical_processors(),
            gpus: clean_adapter_names(device_names(&CLASS_DISPLAY)),
            npus: clean_adapter_names(device_names(&CLASS_COMPUTE_ACCELERATOR)),
            build_arch: Arch::current_build(),
            native_arch: native_arch(),
        }
    }

    /// Reads a string value under `HKEY_LOCAL_MACHINE`.
    fn registry_string(subkey: &str, value: &str) -> Option<String> {
        let subkey = wide(subkey);
        let value = wide(value);
        let mut buf = [0u16; 256];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: the strings are NUL-terminated, and `buf`/`size` describe the
        // same writable buffer.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        clean_text(&string_from_wide_buf(&buf))
    }

    fn cpu_name() -> Option<String> {
        registry_string(
            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
            "ProcessorNameString",
        )
    }

    fn device() -> DeviceInfo {
        let read = |value| registry_string(FIRMWARE_KEY, value);
        DeviceInfo::from_firmware(
            read("SystemManufacturer").as_deref(),
            read("SystemProductName").as_deref(),
            read("SystemFamily").as_deref(),
        )
    }

    /// Names of the present devices in a setup class, preferring the friendly
    /// name and falling back to the device description.
    fn device_names(class: &GUID) -> Vec<String> {
        // SAFETY: the GUID outlives the call; a null enumerator and parent
        // window are allowed.
        let set = unsafe { SetupDiGetClassDevsW(class, null(), null_mut(), DIGCF_PRESENT) };
        if set == -1 {
            return Vec::new();
        }
        let mut names = Vec::new();
        let mut index = 0;
        loop {
            // SAFETY: SP_DEVINFO_DATA is plain data; zero is valid.
            let mut data: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `set` is a valid device information set and `data` is a
            // correctly sized out-parameter.
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) } == 0 {
                break;
            }
            index += 1;
            let name = device_property(set, &data, SPDRP_FRIENDLYNAME)
                .or_else(|| device_property(set, &data, SPDRP_DEVICEDESC));
            names.extend(name);
        }
        // SAFETY: `set` came from SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        names
    }

    fn device_property(set: isize, data: &SP_DEVINFO_DATA, property: u32) -> Option<String> {
        let mut buf = [0u16; 256];
        // SAFETY: `buf` is writable for the byte length passed, and the
        // optional out-parameters may be null.
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                data,
                property,
                null_mut(),
                buf.as_mut_ptr().cast(),
                std::mem::size_of_val(&buf) as u32,
                null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        clean_text(&string_from_wide_buf(&buf))
    }

    fn logical_processors() -> u32 {
        // SAFETY: takes a group number and has no pointer arguments.
        unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }
    }

    fn native_arch() -> Arch {
        // SAFETY: SYSTEM_INFO is plain data; zero is a valid initial value.
        let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a valid out-pointer.
        unsafe { GetNativeSystemInfo(&mut info) };
        // SAFETY: wProcessorArchitecture is the active field of the union
        // after a successful call.
        let code = unsafe { info.Anonymous.Anonymous.wProcessorArchitecture };
        arch_from_code(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_architecture_codes() {
        assert_eq!(arch_from_code(9), Arch::X64);
        assert_eq!(arch_from_code(12), Arch::Arm64);
        assert_eq!(arch_from_code(0), Arch::Other);
    }
}
