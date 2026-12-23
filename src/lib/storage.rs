//! Read-only storage details, temperatures and NVMe health readings for the window.
//!
//! The reader keeps only ordinal labels and supported measurements. Device
//! paths are used for local access and discarded after each refresh.

use std::ops::RangeInclusive;

const PLAUSIBLE_CELSIUS: RangeInclusive<i16> = -20..=150;

/// State of storage-device enumeration for one refresh.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StorageAvailability {
    /// Storage has not been queried yet.
    #[default]
    Pending,
    /// Windows could not enumerate storage devices.
    Unavailable,
    /// Enumeration completed and found no disk interfaces.
    NoDevices,
    /// Every enumerated disk interface could be opened.
    Available,
    /// Enumeration was incomplete or at least one disk could not be opened.
    Partial,
}

/// Storage connection reported by Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageBus {
    Scsi,
    Atapi,
    Ata,
    Ieee1394,
    FibreChannel,
    Usb,
    Raid,
    Iscsi,
    Sas,
    Sata,
    Sd,
    Mmc,
    Virtual,
    FileBackedVirtual,
    Spaces,
    Nvme,
    Scm,
    Ufs,
}

impl StorageBus {
    fn from_raw(value: u32) -> Option<Self> {
        Some(match value {
            1 => Self::Scsi,
            2 => Self::Atapi,
            3 => Self::Ata,
            4 => Self::Ieee1394,
            6 => Self::FibreChannel,
            7 => Self::Usb,
            8 => Self::Raid,
            9 => Self::Iscsi,
            10 => Self::Sas,
            11 => Self::Sata,
            12 => Self::Sd,
            13 => Self::Mmc,
            14 => Self::Virtual,
            15 => Self::FileBackedVirtual,
            16 => Self::Spaces,
            17 => Self::Nvme,
            18 => Self::Scm,
            19 => Self::Ufs,
            _ => return None,
        })
    }

    /// Friendly name for the Windows-reported transport.
    pub fn label(self) -> &'static str {
        match self {
            Self::Scsi => "SCSI",
            Self::Atapi => "ATAPI",
            Self::Ata => "ATA",
            Self::Ieee1394 => "IEEE 1394",
            Self::FibreChannel => "Fibre Channel",
            Self::Usb => "USB",
            Self::Raid => "RAID",
            Self::Iscsi => "iSCSI",
            Self::Sas => "SAS",
            Self::Sata => "SATA",
            Self::Sd => "SD",
            Self::Mmc => "MMC",
            Self::Virtual => "Virtual",
            Self::FileBackedVirtual => "File-backed virtual",
            Self::Spaces => "Storage Spaces",
            Self::Nvme => "NVMe",
            Self::Scm => "SCM",
            Self::Ufs => "UFS",
        }
    }

    fn location(self) -> StorageLocation {
        match self {
            Self::Usb | Self::Ieee1394 => StorageLocation::External,
            Self::Atapi | Self::Ata | Self::Sata | Self::Nvme => StorageLocation::Internal,
            _ => StorageLocation::Unknown,
        }
    }
}

/// Whether Windows' reported bus can distinguish an internal or external drive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StorageLocation {
    Internal,
    External,
    #[default]
    Unknown,
}

/// Measurements from one storage-device interface.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageSnapshot {
    /// Disk interfaces represented by ordinal labels in this refresh.
    pub devices: Vec<StorageDevice>,
    /// Whether enumeration and read-only opens completed.
    pub availability: StorageAvailability,
}

/// Reported details and measurements associated with one ordinal disk label.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageDevice {
    /// A process-local label in enumeration order, never a hardware identifier.
    pub label: String,
    /// Windows' descriptive device name, when available.
    pub model: Option<String>,
    /// Windows' reported storage transport, when available.
    pub bus: Option<StorageBus>,
    /// A conservative classification derived from the reported bus.
    pub location: StorageLocation,
    /// Whether Windows opened the device read-only for this refresh.
    pub handle_opened: bool,
    /// Reported device capacity in bytes.
    pub capacity_bytes: Option<u64>,
    /// Device temperature from `StorageDeviceTemperatureProperty`, in Celsius.
    pub device_temperature_celsius: Option<i16>,
    /// Controller temperature from `StorageAdapterTemperatureProperty`, in Celsius.
    pub controller_temperature_celsius: Option<i16>,
    /// NVMe SMART/health fields. `None` means unavailable, not zero or healthy.
    pub nvme_health: Option<NvmeHealth>,
}

impl StorageDevice {
    /// Whether at least one supported storage measurement was returned.
    pub fn has_readings(&self) -> bool {
        self.capacity_bytes.is_some()
            || self.device_temperature_celsius.is_some()
            || self.controller_temperature_celsius.is_some()
            || self.nvme_health.is_some()
    }

    fn unavailable(label: String, model: Option<String>) -> Self {
        Self {
            label,
            model,
            ..Self::default()
        }
    }
}

/// Selected fields from the NVMe SMART/health log page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NvmeHealth {
    /// Raw NVMe critical-warning flags; zero means no warning flags were set.
    pub critical_warning: u8,
    /// Composite NVMe temperature, in Celsius.
    pub temperature_celsius: Option<i16>,
    /// NVMe-reported available spare percentage, when in range.
    pub available_spare_percent: Option<u8>,
    /// Device-reported threshold for available spare, when in range.
    pub available_spare_threshold_percent: Option<u8>,
    /// Estimated endurance used; the specification permits values above 100.
    pub percentage_used: u8,
    /// Reported media-error counter, when representable without truncation.
    pub media_errors: Option<u64>,
    /// Reported power-on hours, when representable without truncation.
    pub power_on_hours: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Query {
    Capacity,
    Connection,
    DeviceTemperature,
    AdapterTemperature,
    NvmeHealth,
}

/// Builds one device record from only the fixed, read-only query types.
fn device_from_queries(
    label: String,
    handle_opened: bool,
    query: &mut impl FnMut(Query) -> Result<Vec<u8>, u32>,
) -> StorageDevice {
    let bus = query(Query::Connection)
        .ok()
        .and_then(|data| parse_storage_bus(&data));
    let capacity_bytes = query(Query::Capacity)
        .ok()
        .and_then(|data| data.get(..8)?.try_into().ok())
        .map(i64::from_le_bytes)
        .and_then(|length| u64::try_from(length).ok())
        .filter(|&value| value > 0);
    StorageDevice {
        label,
        model: None,
        bus,
        location: bus.map(StorageBus::location).unwrap_or_default(),
        handle_opened,
        capacity_bytes,
        device_temperature_celsius: query(Query::DeviceTemperature)
            .ok()
            .and_then(|data| parse_temperature(&data)),
        controller_temperature_celsius: query(Query::AdapterTemperature)
            .ok()
            .and_then(|data| parse_temperature(&data)),
        nvme_health: query(Query::NvmeHealth)
            .ok()
            .and_then(|data| parse_nvme_health(&data)),
    }
}

fn collect_paths(
    mut interfaces: Vec<(Vec<u16>, Option<String>)>,
    enumeration_complete: bool,
    read_device: &mut dyn FnMut(&[u16], String) -> Option<StorageDevice>,
) -> StorageSnapshot {
    const MAX_DEVICES: usize = 64;

    let mut complete = enumeration_complete && interfaces.len() <= MAX_DEVICES;
    interfaces.truncate(MAX_DEVICES);
    if interfaces.is_empty() {
        return StorageSnapshot {
            devices: Vec::new(),
            availability: if complete {
                StorageAvailability::NoDevices
            } else {
                StorageAvailability::Unavailable
            },
        };
    }

    let mut devices = Vec::with_capacity(interfaces.len());
    for (index, (path, model)) in interfaces.iter().enumerate() {
        let label = format!("Drive {}", index + 1);
        match read_device(path, label.clone()) {
            Some(mut device) => {
                device.model.clone_from(model);
                devices.push(device);
            }
            None => {
                complete = false;
                devices.push(StorageDevice::unavailable(label, model.clone()));
            }
        }
    }
    StorageSnapshot {
        devices,
        availability: if complete {
            StorageAvailability::Available
        } else {
            StorageAvailability::Partial
        },
    }
}

fn parse_storage_bus(data: &[u8]) -> Option<StorageBus> {
    const DESCRIPTOR_HEADER_SIZE: usize = 36;
    const BUS_TYPE_OFFSET: usize = 28;

    let version = usize::try_from(read_u32(data, 0)?).ok()?;
    let size = usize::try_from(read_u32(data, 4)?).ok()?;
    if version < DESCRIPTOR_HEADER_SIZE
        || size < DESCRIPTOR_HEADER_SIZE
        || data.len() < DESCRIPTOR_HEADER_SIZE
    {
        return None;
    }
    StorageBus::from_raw(read_u32(data, BUS_TYPE_OFFSET)?)
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn read_i16(data: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_le_bytes(
        data.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn parse_temperature(data: &[u8]) -> Option<i16> {
    const HEADER_SIZE: usize = 24;
    const INFO_SIZE: usize = 16;

    let version = usize::try_from(read_u32(data, 0)?).ok()?;
    let size = usize::try_from(read_u32(data, 4)?).ok()?;
    let count = usize::from(read_u16(data, 12)?);
    if version < HEADER_SIZE
        || size < HEADER_SIZE
        || size > data.len()
        || count == 0
        || count > (size - HEADER_SIZE) / INFO_SIZE
    {
        return None;
    }

    (0..count).find_map(|index| {
        let offset = HEADER_SIZE.checked_add(index.checked_mul(INFO_SIZE)?)?;
        let temperature = read_i16(data, offset.checked_add(2)?)?;
        PLAUSIBLE_CELSIUS
            .contains(&temperature)
            .then_some(temperature)
    })
}

fn parse_nvme_counter(data: &[u8]) -> Option<u64> {
    let bytes: &[u8; 16] = data.try_into().ok()?;
    if bytes[8..].iter().any(|&byte| byte != 0) {
        return None;
    }
    Some(u64::from_le_bytes(bytes[..8].try_into().ok()?))
}

fn parse_nvme_health(data: &[u8]) -> Option<NvmeHealth> {
    const DESCRIPTOR_SIZE: usize = 48;
    const PROTOCOL_SPECIFIC_SIZE: usize = 40;
    const LOG_SIZE: usize = 512;

    let version = usize::try_from(read_u32(data, 0)?).ok()?;
    let size = usize::try_from(read_u32(data, 4)?).ok()?;
    let protocol_type = read_u32(data, 8)?;
    let data_type = read_u32(data, 12)?;
    let log_page = read_u32(data, 16)?;
    let data_offset = usize::try_from(read_u32(data, 24)?).ok()?;
    let data_length = usize::try_from(read_u32(data, 28)?).ok()?;
    let log_start = 8usize.checked_add(data_offset)?;
    let data_end = log_start.checked_add(data_length)?;
    let log_end = log_start.checked_add(LOG_SIZE)?;
    if version != DESCRIPTOR_SIZE
        || size < DESCRIPTOR_SIZE
        || size > data.len()
        || protocol_type != 3
        || data_type != 2
        || log_page != 2
        || data_offset < PROTOCOL_SPECIFIC_SIZE
        || data_length < LOG_SIZE
        || data_end > data.len()
        || log_end > data.len()
    {
        return None;
    }

    let log = &data[log_start..log_end];
    let kelvin = read_u16(log, 1)?;
    let temperature_celsius = i32::from(kelvin)
        .checked_sub(273)
        .and_then(|value| i16::try_from(value).ok())
        .filter(|value| PLAUSIBLE_CELSIUS.contains(value));
    Some(NvmeHealth {
        critical_warning: *log.first()?,
        temperature_celsius,
        available_spare_percent: (log[3] <= 100).then_some(log[3]),
        available_spare_threshold_percent: (log[4] <= 100).then_some(log[4]),
        percentage_used: log[5],
        media_errors: parse_nvme_counter(&log[160..176]),
        power_on_hours: parse_nvme_counter(&log[128..144]),
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SP_DEVINFO_DATA, SPDRP_DEVICEDESC, SetupDiGetDeviceRegistryPropertyW,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::core::GUID;

    use super::{Query, StorageDevice, StorageSnapshot, collect_paths};
    use crate::device::clean_text;
    use crate::win::string_from_wide_buf;

    const GUID_DEVINTERFACE_DISK: GUID = GUID {
        data1: 0x53f5_6307,
        data2: 0xb6bf,
        data3: 0x11d0,
        data4: [0x94, 0xf2, 0x00, 0xa0, 0xc9, 0x1e, 0xfb, 0x8b],
    };
    const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405c;
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002d_1400;
    const STORAGE_DEVICE_PROPERTY: u32 = 0;
    const STORAGE_ADAPTER_TEMPERATURE_PROPERTY: u32 = 51;
    const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 52;
    const STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY: u32 = 50;
    const PROTOCOL_NVME: u32 = 3;
    const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;
    const NVME_HEALTH_INFO_LOG_PAGE: u32 = 2;
    const PROTOCOL_SPECIFIC_SIZE: u32 = 40;
    const HEALTH_LOG_SIZE: u32 = 512;
    const PROPERTY_BUFFER_SIZE: usize = 4096;
    const STORAGE_DESCRIPTOR_HEADER_SIZE: usize = 36;
    const ERROR_INVALID_DATA: u32 = 13;
    const ERROR_INVALID_PARAMETER: u32 = 87;

    struct DiskHandle(HANDLE);

    impl Drop for DiskHandle {
        fn drop(&mut self) {
            // SAFETY: this wrapper owns the successfully opened handle and drops it once.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Enumerates current disk interfaces and makes only the fixed read-only queries.
    pub fn read() -> StorageSnapshot {
        let (interfaces, complete) =
            crate::fan::device_paths_with(&GUID_DEVINTERFACE_DISK, &mut storage_model);
        collect_paths(interfaces, complete, &mut read_device)
    }

    pub(super) fn read_device(path: &[u16], label: String) -> Option<StorageDevice> {
        read_device_with(path, label, crate::fan::open_read_only, query_device)
    }

    fn storage_model(set: isize, data: &SP_DEVINFO_DATA) -> Option<String> {
        let mut buffer = [0u16; 256];
        // SAFETY: the buffer is writable for the byte length passed, and the
        // unused output parameters may be null.
        let read = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                data,
                SPDRP_DEVICEDESC,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                std::mem::size_of_val(&buffer) as u32,
                null_mut(),
            )
        };
        (read != 0)
            .then(|| string_from_wide_buf(&buffer))
            .and_then(|value| clean_text(&value))
    }

    pub(super) fn read_device_with(
        path: &[u16],
        label: String,
        open: impl FnOnce(&[u16], u32) -> HANDLE,
        mut run_query: impl FnMut(HANDLE, Query) -> Result<Vec<u8>, u32>,
    ) -> Option<StorageDevice> {
        if path.last() != Some(&0) {
            return None;
        }
        let handle = open(path, 0);
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let handle = DiskHandle(handle);
        let mut query = |kind| run_query(handle.0, kind);
        Some(super::device_from_queries(label, true, &mut query))
    }

    fn query_input(kind: Query) -> Vec<u8> {
        match kind {
            Query::Capacity => Vec::new(),
            Query::Connection | Query::DeviceTemperature | Query::AdapterTemperature => {
                let property = match kind {
                    Query::Connection => STORAGE_DEVICE_PROPERTY,
                    Query::DeviceTemperature => STORAGE_DEVICE_TEMPERATURE_PROPERTY,
                    Query::AdapterTemperature => STORAGE_ADAPTER_TEMPERATURE_PROPERTY,
                    _ => unreachable!(),
                };
                let mut input = vec![0; 9];
                input[..4].copy_from_slice(&property.to_le_bytes());
                input[4..8].copy_from_slice(&0u32.to_le_bytes());
                input
            }
            Query::NvmeHealth => {
                let mut input = vec![0; 8 + PROTOCOL_SPECIFIC_SIZE as usize];
                input[..4]
                    .copy_from_slice(&STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY.to_le_bytes());
                input[4..8].copy_from_slice(&0u32.to_le_bytes());
                for (offset, value) in [
                    (8, PROTOCOL_NVME),
                    (12, NVME_DATA_TYPE_LOG_PAGE),
                    (16, NVME_HEALTH_INFO_LOG_PAGE),
                    (20, 0),
                    (24, PROTOCOL_SPECIFIC_SIZE),
                    (28, HEALTH_LOG_SIZE),
                ] {
                    input[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                }
                input
            }
        }
    }

    fn query_code(kind: Query) -> u32 {
        match kind {
            Query::Capacity => IOCTL_DISK_GET_LENGTH_INFO,
            Query::Connection
            | Query::DeviceTemperature
            | Query::AdapterTemperature
            | Query::NvmeHealth => IOCTL_STORAGE_QUERY_PROPERTY,
        }
    }

    pub(super) fn query_device_with(
        kind: Query,
        mut control: impl FnMut(u32, &[u8], u32, &mut [u8], u32) -> Result<u32, u32>,
    ) -> Result<Vec<u8>, u32> {
        let input = query_input(kind);
        let output_size = match kind {
            Query::Capacity => 8,
            Query::Connection => STORAGE_DESCRIPTOR_HEADER_SIZE,
            Query::DeviceTemperature | Query::AdapterTemperature => PROPERTY_BUFFER_SIZE,
            Query::NvmeHealth => 8 + PROTOCOL_SPECIFIC_SIZE as usize + HEALTH_LOG_SIZE as usize,
        };
        let input_size = u32::try_from(input.len()).map_err(|_| ERROR_INVALID_PARAMETER)?;
        let output_size_u32 = u32::try_from(output_size).map_err(|_| ERROR_INVALID_PARAMETER)?;
        let mut output = vec![0; output_size];
        let returned = control(
            query_code(kind),
            &input,
            input_size,
            &mut output,
            output_size_u32,
        )?;
        let returned = usize::try_from(returned).map_err(|_| ERROR_INVALID_DATA)?;
        if returned > output.len() {
            return Err(ERROR_INVALID_DATA);
        }
        output.truncate(returned);
        Ok(output)
    }

    fn query_device(handle: HANDLE, kind: Query) -> Result<Vec<u8>, u32> {
        query_device_with(kind, |code, input, input_size, output, output_size| {
            let input_ptr = if input.is_empty() {
                null()
            } else {
                input.as_ptr().cast::<c_void>()
            };
            let mut returned = 0;
            // SAFETY: the handle is live and read-only; the fixed query enum selects
            // only length or STORAGE_PROPERTY_QUERY requests, with bounded buffers.
            if unsafe {
                DeviceIoControl(
                    handle,
                    code,
                    input_ptr,
                    input_size,
                    output.as_mut_ptr().cast(),
                    output_size,
                    &mut returned,
                    null_mut(),
                )
            } == 0
            {
                // SAFETY: read the error immediately after the failed synchronous call.
                return Err(unsafe { GetLastError() });
            }
            Ok(returned)
        })
    }
}

#[cfg(windows)]
pub use platform::read;

#[cfg(test)]
#[path = "tests/storage.rs"]
mod tests;
