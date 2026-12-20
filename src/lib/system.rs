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
        DIGCF_PRESENT, DIREG_DRV, SP_DEVINFO_DATA, SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_MFG,
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDeviceRegistryPropertyW, SetupDiOpenDevRegKey,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, REG_SZ, RegCloseKey, RegQueryValueExW,
    };
    use windows_sys::Win32::System::SystemInformation::{GetNativeSystemInfo, SYSTEM_INFO};
    use windows_sys::Win32::System::Threading::GetActiveProcessorCount;
    use windows_sys::core::GUID;

    use super::arch_from_code;
    use crate::device::{DeviceInfo, clean_adapter_names, clean_text};
    use crate::model::{AcceleratorInfo, Arch, SystemInfo};
    use crate::win::{local_machine_string, string_from_wide_buf};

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
        let gpus = clean_adapter_names(device_names(&CLASS_DISPLAY));
        let npus = clean_adapter_names(device_names(&CLASS_COMPUTE_ACCELERATOR));
        SystemInfo {
            device: device(),
            cpu_name: cpu_name().unwrap_or_else(|| "Unknown processor".to_string()),
            logical_processors: logical_processors(),
            gpu_details: accelerator_details(&CLASS_DISPLAY),
            npu_details: accelerator_details(&CLASS_COMPUTE_ACCELERATOR),
            gpus,
            npus,
            build_arch: Arch::current_build(),
            native_arch: native_arch(),
            hardware: crate::hardware::detect(),
        }
    }

    fn registry_string(subkey: &str, value: &str) -> Option<String> {
        local_machine_string(subkey, value).and_then(|text| clean_text(&text))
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

    /// Stable display or compute-accelerator details from SetupAPI and the
    /// device driver's registry key. No instance ID or identifying value is
    /// retained.
    fn accelerator_details(class: &GUID) -> Vec<AcceleratorInfo> {
        // SAFETY: the GUID outlives the call; a null enumerator and parent
        // window are allowed.
        let set = unsafe { SetupDiGetClassDevsW(class, null(), null_mut(), DIGCF_PRESENT) };
        if set == -1 {
            return Vec::new();
        }
        let mut details = Vec::new();
        let mut index = 0;
        loop {
            // SAFETY: SP_DEVINFO_DATA is plain data; zero is a valid initial value.
            let mut data: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `set` is a valid device information set and `data` is a
            // correctly sized out-parameter.
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) } == 0 {
                break;
            }
            index += 1;
            let Some(name) = device_property(set, &data, SPDRP_FRIENDLYNAME)
                .or_else(|| device_property(set, &data, SPDRP_DEVICEDESC))
            else {
                continue;
            };
            if crate::device::is_virtual_display(&name) {
                continue;
            }
            let manufacturer = device_property(set, &data, SPDRP_MFG);
            let driver_version = driver_version(set, &data);
            details.push(AcceleratorInfo {
                name,
                manufacturer,
                driver_version,
            });
        }
        // SAFETY: `set` came from SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        details
    }

    fn driver_version(set: isize, data: &SP_DEVINFO_DATA) -> Option<String> {
        const DICS_FLAG_GLOBAL: u32 = 1;
        // SAFETY: `set` and `data` identify an existing present device.
        let key =
            unsafe { SetupDiOpenDevRegKey(set, data, DICS_FLAG_GLOBAL, 0, DIREG_DRV, KEY_READ) };
        if key.is_null() {
            return None;
        }
        let result = registry_sz(key, "DriverVersion");
        // SAFETY: `key` is a valid HKEY returned by SetupDiOpenDevRegKey.
        unsafe { RegCloseKey(key) };
        result.and_then(|text| clean_text(&text))
    }

    fn registry_sz(key: HKEY, value_name: &str) -> Option<String> {
        let value = crate::win::wide(value_name);
        let mut buf = [0u16; 256];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let mut kind = 0u32;
        // SAFETY: `key` is valid, `value` is NUL-terminated, and `buf`/`size`
        // describe the same writable buffer.
        let status = unsafe {
            RegQueryValueExW(
                key,
                value.as_ptr(),
                null_mut(),
                &mut kind,
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 || kind != REG_SZ {
            return None;
        }
        Some(string_from_wide_buf(&buf))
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
#[path = "tests/system.rs"]
mod tests;
