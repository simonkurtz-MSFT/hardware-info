//! Read-only optical-drive inventory from the Windows device database.
//!
//! Enumeration uses only present CD-ROM setup-class devices. It does not open
//! a drive, inspect a disc, read media, or retain device instance identifiers.

use crate::device::clean_text;
use crate::model::{InventoryAvailability, OpticalDrive, OpticalDriveInventory, OpticalDriveKind};

fn classify(name: &str, description: Option<&str>) -> OpticalDriveKind {
    let text = format!("{name} {}", description.unwrap_or_default()).to_ascii_lowercase();
    if text.contains("blu-ray") || text.contains("bd-rom") || text.contains("uhd") {
        OpticalDriveKind::BluRay
    } else if text.contains("dvd") || text.contains("dvd-rom") || text.contains("superdrive") {
        OpticalDriveKind::Dvd
    } else if text.contains("cd-rom")
        || text.contains("cd/rw")
        || text.contains("compact disc")
        || text.contains("cd drive")
    {
        OpticalDriveKind::Cd
    } else {
        OpticalDriveKind::Unknown
    }
}

fn drive_from_properties(
    friendly_name: Option<&str>,
    description: Option<&str>,
    manufacturer: Option<&str>,
    bus: Option<&str>,
) -> Option<OpticalDrive> {
    let description = description.and_then(clean_text);
    let name = friendly_name
        .and_then(clean_text)
        .or_else(|| description.clone())?;
    let kind = classify(&name, description.as_deref());
    Some(OpticalDrive {
        kind,
        name,
        description,
        manufacturer: manufacturer.and_then(clean_text),
        bus: bus.and_then(clean_text),
    })
}

fn finish_inventory(drives: Vec<OpticalDrive>, complete: bool) -> OpticalDriveInventory {
    let availability = match (drives.len(), complete) {
        (_, false) if drives.is_empty() => InventoryAvailability::Unavailable,
        (_, false) => InventoryAvailability::Partial,
        (0, true) => InventoryAvailability::NotDetected,
        (_, true) => InventoryAvailability::Available,
    };
    OpticalDriveInventory {
        drives,
        availability,
    }
}

pub fn detect() -> OpticalDriveInventory {
    platform::detect()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_PRESENT, SP_DEVINFO_DATA, SPDRP_DEVICEDESC, SPDRP_ENUMERATOR_NAME,
        SPDRP_FRIENDLYNAME, SPDRP_MFG, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
        SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW,
    };
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, GetLastError};
    use windows_sys::core::GUID;

    use super::{OpticalDriveInventory, drive_from_properties, finish_inventory};
    use crate::device::clean_text;
    use crate::win::string_from_wide_buf;

    /// GUID_DEVCLASS_CDROM.
    const CLASS_CDROM: GUID = GUID {
        data1: 0x4d36_e965,
        data2: 0xe325,
        data3: 0x11ce,
        data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };

    pub fn detect() -> OpticalDriveInventory {
        // SAFETY: the class GUID outlives the call; null enumerator and parent
        // window are permitted for a present-device class inventory.
        let set = unsafe { SetupDiGetClassDevsW(&CLASS_CDROM, null(), null_mut(), DIGCF_PRESENT) };
        if set == -1 {
            return OpticalDriveInventory::default();
        }

        let mut drives = Vec::new();
        let mut complete = true;
        let mut index = 0;
        loop {
            // SAFETY: the structure is plain output data and receives its size.
            let mut data: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `set` is a valid device information set and `data` is sized.
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) } == 0 {
                // SAFETY: read the error immediately after the failed enumeration call.
                complete = unsafe { GetLastError() } == ERROR_NO_MORE_ITEMS;
                break;
            }
            index += 1;
            if let Some(drive) = drive_for_device(set, &data, &mut complete) {
                drives.push(drive);
            }
        }

        // SAFETY: `set` was returned by SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        finish_inventory(drives, complete)
    }

    fn drive_for_device(
        set: isize,
        data: &SP_DEVINFO_DATA,
        complete: &mut bool,
    ) -> Option<crate::model::OpticalDrive> {
        let description = device_property(set, data, SPDRP_DEVICEDESC);
        let friendly_name = device_property(set, data, SPDRP_FRIENDLYNAME);
        let manufacturer = device_property(set, data, SPDRP_MFG);
        let bus = device_property(set, data, SPDRP_ENUMERATOR_NAME);
        let Some(drive) = drive_from_properties(
            friendly_name.as_deref(),
            description.as_deref(),
            manufacturer.as_deref(),
            bus.as_deref(),
        ) else {
            *complete = false;
            return None;
        };
        Some(drive)
    }

    fn device_property(set: isize, data: &SP_DEVINFO_DATA, property: u32) -> Option<String> {
        let mut buf = [0u16; 256];
        // SAFETY: `buf` is writable for the byte length passed and the optional
        // output parameters may be null.
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                data,
                property,
                null_mut(),
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
                null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        clean_text(&string_from_wide_buf(&buf))
    }
}

#[cfg(test)]
#[path = "tests/optical.rs"]
mod tests;
