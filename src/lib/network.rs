//! Local, read-only inventory of physical network adapters and Bluetooth radios.
//!
//! The reader uses present-device metadata from SetupAPI. It does not query
//! network interfaces, connection state, addresses, nearby devices or traffic.

#[cfg(any(windows, test))]
use crate::device::clean_text;
#[cfg(any(windows, test))]
use crate::model::NetworkHardware;
#[cfg(any(windows, test))]
use crate::model::{AdapterInventory, AdapterKind, HardwareAdapter, InventoryAvailability};

/// Reads the available adapter descriptions once during system discovery.
#[cfg(windows)]
pub fn detect() -> NetworkHardware {
    platform::detect()
}

#[cfg(any(windows, test))]
fn classify_network_adapter(name: &str, description: Option<&str>) -> AdapterKind {
    let text = format!("{name} {}", description.unwrap_or_default()).to_ascii_lowercase();
    if ["wireless", "wi-fi", "wifi", "wlan", "802.11", "80211"]
        .iter()
        .any(|term| text.contains(term))
    {
        AdapterKind::Wifi
    } else if ["ethernet", "gigabit", "gbe", "802.3"]
        .iter()
        .any(|term| text.contains(term))
    {
        AdapterKind::Ethernet
    } else {
        AdapterKind::OtherNetwork
    }
}

#[cfg(any(windows, test))]
fn adapter_from_properties(
    kind: AdapterKind,
    friendly_name: Option<&str>,
    description: Option<&str>,
    manufacturer: Option<&str>,
    bus: Option<&str>,
) -> Option<HardwareAdapter> {
    let description = description.and_then(clean_text);
    let name = friendly_name
        .and_then(clean_text)
        .or_else(|| description.clone())?;
    Some(HardwareAdapter {
        kind,
        name,
        description,
        manufacturer: manufacturer.and_then(clean_text),
        bus: bus.and_then(clean_text),
    })
}

#[cfg(any(windows, test))]
fn inventory_availability(adapter_count: usize, complete: bool) -> InventoryAvailability {
    match (adapter_count, complete) {
        (_, false) if adapter_count == 0 => InventoryAvailability::Unavailable,
        (_, false) => InventoryAvailability::Partial,
        (0, true) => InventoryAvailability::NotDetected,
        (_, true) => InventoryAvailability::Available,
    }
}

#[cfg(any(windows, test))]
fn finish_inventory(adapters: Vec<HardwareAdapter>, complete: bool) -> AdapterInventory {
    let availability = inventory_availability(adapters.len(), complete);
    AdapterInventory {
        adapters,
        availability,
    }
}

#[cfg(any(windows, test))]
fn is_physical_enumerator(name: &str) -> bool {
    ["pci", "usb", "acpi", "sd", "sdio", "i2c", "spi", "pcmcia"]
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

#[cfg(any(windows, test))]
fn is_software_enumerator(name: &str) -> bool {
    ["root", "swd", "vmbus", "bthenum", "bthle", "bthledevice"]
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

#[cfg(any(windows, test))]
fn is_bluetooth_radio_service(service: &str) -> bool {
    ["bthusb", "bthmini"]
        .iter()
        .any(|candidate| service.eq_ignore_ascii_case(candidate))
}

#[cfg(any(windows, test))]
fn is_bluetooth_peripheral_service(service: &str) -> bool {
    ["bthenum", "bthleenum"]
        .iter()
        .any(|candidate| service.eq_ignore_ascii_case(candidate))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_PRESENT, SP_DEVINFO_DATA, SPDRP_DEVICEDESC, SPDRP_ENUMERATOR_NAME,
        SPDRP_FRIENDLYNAME, SPDRP_MFG, SPDRP_SERVICE, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW,
    };
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, GetLastError};
    use windows_sys::core::GUID;

    use super::{
        AdapterInventory, AdapterKind, HardwareAdapter, NetworkHardware, adapter_from_properties,
        classify_network_adapter, finish_inventory, is_bluetooth_peripheral_service,
        is_bluetooth_radio_service, is_physical_enumerator, is_software_enumerator,
    };
    use crate::device::clean_text;
    use crate::win::string_from_wide_buf;

    /// Windows' network-device setup class.
    const CLASS_NETWORK: GUID = GUID {
        data1: 0x4d36_e972,
        data2: 0xe325,
        data3: 0x11ce,
        data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };

    /// Windows' Bluetooth setup class.
    const CLASS_BLUETOOTH: GUID = GUID {
        data1: 0xe0cb_f06c,
        data2: 0xcd8b,
        data3: 0x4647,
        data4: [0xbb, 0x8a, 0x26, 0x3b, 0x43, 0xf0, 0xf9, 0x74],
    };

    pub fn detect() -> NetworkHardware {
        NetworkHardware {
            network: enumerate(&CLASS_NETWORK, DeviceClass::Network),
            bluetooth: enumerate(&CLASS_BLUETOOTH, DeviceClass::Bluetooth),
        }
    }

    #[derive(Clone, Copy)]
    enum DeviceClass {
        Network,
        Bluetooth,
    }

    fn enumerate(class: &GUID, kind: DeviceClass) -> AdapterInventory {
        // SAFETY: the class GUID outlives the call; null enumerator and parent
        // window are permitted for a present-device class inventory.
        let set = unsafe { SetupDiGetClassDevsW(class, null(), null_mut(), DIGCF_PRESENT) };
        if set == -1 {
            return AdapterInventory::default();
        }

        let mut adapters = Vec::new();
        let mut complete = true;
        let mut index = 0;
        loop {
            // SAFETY: SP_DEVINFO_DATA is plain output data and zero is a valid
            // initial value before setting its required size.
            let mut data: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `set` is a valid device information set and `data` is a
            // correctly sized output structure.
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) } == 0 {
                // SAFETY: reads the error from the immediately preceding call.
                complete = unsafe { GetLastError() } == ERROR_NO_MORE_ITEMS;
                break;
            }
            index += 1;
            if let Some(adapter) = adapter_for_device(set, &data, kind, &mut complete) {
                adapters.push(adapter);
            }
        }

        // SAFETY: `set` came from SetupDiGetClassDevsW and is destroyed once.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        finish_inventory(adapters, complete)
    }

    fn adapter_for_device(
        set: isize,
        data: &SP_DEVINFO_DATA,
        class: DeviceClass,
        complete: &mut bool,
    ) -> Option<HardwareAdapter> {
        let bus = device_property(set, data, SPDRP_ENUMERATOR_NAME);
        match class {
            DeviceClass::Network => {
                let Some(bus_name) = bus.as_deref() else {
                    *complete = false;
                    return None;
                };
                if is_software_enumerator(bus_name) {
                    return None;
                }
                if !is_physical_enumerator(bus_name) {
                    *complete = false;
                    return None;
                }
                let description = device_property(set, data, SPDRP_DEVICEDESC);
                let friendly_name = device_property(set, data, SPDRP_FRIENDLYNAME);
                let Some(name) = friendly_name.as_deref().or(description.as_deref()) else {
                    *complete = false;
                    return None;
                };
                let adapter_kind = classify_network_adapter(name, description.as_deref());
                if adapter_kind == AdapterKind::OtherNetwork {
                    *complete = false;
                }
                let Some(adapter) = adapter_from_properties(
                    adapter_kind,
                    friendly_name.as_deref(),
                    description.as_deref(),
                    device_property(set, data, SPDRP_MFG).as_deref(),
                    bus.as_deref(),
                ) else {
                    *complete = false;
                    return None;
                };
                Some(adapter)
            }
            DeviceClass::Bluetooth => {
                let Some(service) = device_property(set, data, SPDRP_SERVICE) else {
                    *complete = false;
                    return None;
                };
                if !is_bluetooth_radio_service(&service) {
                    if !is_bluetooth_peripheral_service(&service)
                        && !is_software_enumerator(bus.as_deref().unwrap_or_default())
                    {
                        *complete = false;
                    }
                    return None;
                }
                let description = device_property(set, data, SPDRP_DEVICEDESC);
                let friendly_name = device_property(set, data, SPDRP_FRIENDLYNAME);
                let Some(adapter) = adapter_from_properties(
                    AdapterKind::Bluetooth,
                    friendly_name.as_deref(),
                    description.as_deref(),
                    device_property(set, data, SPDRP_MFG).as_deref(),
                    bus.as_deref(),
                ) else {
                    *complete = false;
                    return None;
                };
                Some(adapter)
            }
        }
    }

    fn device_property(set: isize, data: &SP_DEVINFO_DATA, property: u32) -> Option<String> {
        let mut buffer = [0u16; 256];
        // SAFETY: the buffer is writable for the byte length passed and the
        // unused output parameters may be null.
        let read = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                data,
                property,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                size_of::<[u16; 256]>() as u32,
                null_mut(),
            )
        };
        (read != 0)
            .then(|| string_from_wide_buf(&buffer))
            .and_then(|value| clean_text(&value))
    }
}

#[cfg(test)]
#[path = "tests/network.rs"]
mod tests;
