//! Memory-module and processor-speed facts from the firmware's SMBIOS table.
//!
//! # Privacy
//!
//! The same table also carries identifying data for the machine and its parts.
//! This module reads only the fields listed in [`parse`], each by its fixed
//! offset. Every other field is skipped: it is never copied, shown, stored or
//! put into any type here. On Windows, the raw table lives in memory only while
//! `read` parses it and is dropped before `read` returns.
//!
//! The parser is pure, so a unit test can prove that identifying strings in a
//! table never reach its output.

use crate::device::{clean_text, looks_like_placeholder};

/// SMBIOS structure types that [`parse`] reads.
const TYPE_PROCESSOR: u8 = 4;
const TYPE_MEMORY_DEVICE: u8 = 17;
const TYPE_END_OF_TABLE: u8 = 127;

/// Speeds the firmware reports for the processor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessorFirmware {
    /// Highest speed the firmware says the processor supports, in MHz.
    pub max_mhz: Option<u32>,
    /// External (bus) clock in MHz.
    pub external_mhz: Option<u32>,
}

/// One memory slot or soldered memory device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryModule {
    /// Slot or channel name the firmware gives it, such as `DIMM A1`.
    pub locator: Option<String>,
    /// False for an empty slot.
    pub populated: bool,
    /// Capacity in MB; `None` when the slot is empty or the size is unknown.
    pub size_mb: Option<u32>,
    /// Memory technology, such as `DDR5`.
    pub kind: Option<&'static str>,
    /// Physical form, such as `SO-DIMM`.
    pub form: Option<&'static str>,
    /// Speed the module is rated for, in MT/s.
    pub rated_mts: Option<u32>,
    /// Speed the module runs at now, in MT/s.
    pub configured_mts: Option<u32>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
}

/// The facts [`parse`] extracts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Smbios {
    pub processor: Option<ProcessorFirmware>,
    pub modules: Vec<MemoryModule>,
}

/// One structure of the table: its fixed-size part and its string set.
struct Structure<'a> {
    kind: u8,
    /// The fixed-size part, including the 4-byte header.
    data: &'a [u8],
    /// The string set, without the terminating double NUL.
    strings: &'a [u8],
}

impl Structure<'_> {
    /// Reads a field only when the structure is long enough to contain it, so
    /// fields added by newer SMBIOS versions read as absent on older firmware.
    fn u8_at(&self, offset: usize) -> Option<u8> {
        self.data.get(offset).copied()
    }

    fn u16_at(&self, offset: usize) -> Option<u16> {
        let bytes = self.data.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32_at(&self, offset: usize) -> Option<u32> {
        let bytes = self.data.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// The string whose 1-based index is stored at `offset`. Placeholder
    /// text that firmware leaves in unfilled fields reads as absent.
    fn string_at(&self, offset: usize) -> Option<String> {
        let index = usize::from(self.u8_at(offset)?);
        let raw = self.strings.split(|&b| b == 0).nth(index.checked_sub(1)?)?;
        let text = clean_text(&String::from_utf8_lossy(raw))?;
        (!looks_like_placeholder(&text)).then_some(text)
    }
}

/// Walks the structures of `table`, stopping at the end marker or at the
/// first structure that does not fit.
fn structures(table: &[u8]) -> impl Iterator<Item = Structure<'_>> {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let header = table.get(offset..offset + 4)?;
        let kind = header[0];
        let length = usize::from(header[1]);
        if kind == TYPE_END_OF_TABLE || length < 4 {
            return None;
        }
        let data = table.get(offset..offset + length)?;
        let rest = table.get(offset + length..)?;
        // The string set ends with two NULs; with no strings that is all
        // there is.
        let strings_len = rest.windows(2).position(|pair| pair == [0, 0])?;
        offset += length + strings_len + 2;
        Some(Structure {
            kind,
            data,
            strings: &rest[..strings_len],
        })
    })
}

/// Parses the SMBIOS structure table in `table`.
///
/// Fields read, and nothing else:
/// - Processor (type 4): external clock, maximum speed.
/// - Memory device (type 17): locator, size, form factor, memory type, speed,
///   configured speed, manufacturer and part number.
pub fn parse(table: &[u8]) -> Smbios {
    let mut result = Smbios::default();
    for structure in structures(table) {
        match structure.kind {
            TYPE_PROCESSOR if result.processor.is_none() => {
                result.processor = Some(processor(&structure));
            }
            TYPE_MEMORY_DEVICE => result.modules.push(memory_module(&structure)),
            _ => {}
        }
    }
    result
}

/// A speed field in MHz: 0 and 0xFFFF both mean the firmware does not know.
fn speed(value: Option<u16>) -> Option<u32> {
    value.filter(|&v| v != 0 && v != u16::MAX).map(u32::from)
}

fn processor(structure: &Structure) -> ProcessorFirmware {
    ProcessorFirmware {
        external_mhz: speed(structure.u16_at(0x12)),
        max_mhz: speed(structure.u16_at(0x14)),
    }
}

fn memory_module(structure: &Structure) -> MemoryModule {
    let (populated, size_mb) = match structure.u16_at(0x0C) {
        Some(0) => (false, None),
        Some(0x7FFF) => (
            true,
            structure
                .u32_at(0x1C)
                .map(|extended| extended & 0x7FFF_FFFF),
        ),
        Some(size) if size != u16::MAX && size & 0x8000 != 0 => {
            // Bit 15 selects kilobytes.
            (true, Some(u32::from(size & 0x7FFF).div_ceil(1024)))
        }
        Some(size) if size != u16::MAX => (true, Some(u32::from(size))),
        _ => (true, None),
    };
    MemoryModule {
        locator: structure.string_at(0x10),
        populated,
        size_mb,
        kind: structure.u8_at(0x12).and_then(memory_kind),
        form: structure.u8_at(0x0E).and_then(form_factor),
        rated_mts: speed(structure.u16_at(0x15)),
        configured_mts: speed(structure.u16_at(0x20)),
        manufacturer: structure.string_at(0x17),
        part_number: structure.string_at(0x1A),
    }
}

/// Memory technology from the SMBIOS "memory device type" code.
fn memory_kind(code: u8) -> Option<&'static str> {
    Some(match code {
        0x12 => "DDR",
        0x13 => "DDR2",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x24 => "HBM3",
        _ => return None,
    })
}

/// Physical form from the SMBIOS "form factor" code. Chips mounted on the
/// board (chip, row of chips, die) are shown as soldered.
fn form_factor(code: u8) -> Option<&'static str> {
    Some(match code {
        0x05 | 0x0B | 0x10 => "soldered",
        0x09 => "DIMM",
        0x0C => "RIMM",
        0x0D => "SO-DIMM",
        0x0F => "FB-DIMM",
        _ => return None,
    })
}

#[cfg(windows)]
pub use platform::read;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ptr::null_mut;

    use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;

    use super::{Smbios, parse};

    /// The `'RSMB'` firmware table provider.
    const RAW_SMBIOS: u32 = 0x5253_4D42;
    /// `RawSMBIOSData` starts with a method byte, the version and a length.
    const HEADER_LEN: usize = 8;

    /// Reads and parses the firmware table, or returns nothing when the
    /// firmware offers none. The raw table is dropped before returning.
    pub fn read() -> Smbios {
        read_with(|buffer| {
            let pointer = if buffer.is_empty() {
                null_mut()
            } else {
                buffer.as_mut_ptr().cast()
            };
            // SAFETY: an empty buffer requests the size; otherwise the slice is writable.
            unsafe { GetSystemFirmwareTable(RAW_SMBIOS, 0, pointer, buffer.len() as u32) }
        })
    }

    pub(super) fn read_with(mut fetch: impl FnMut(&mut [u8]) -> u32) -> Smbios {
        raw_table(&mut fetch)
            .map(|table| parse(&table))
            .unwrap_or_default()
    }

    fn raw_table(fetch: &mut dyn FnMut(&mut [u8]) -> u32) -> Option<Vec<u8>> {
        let size = fetch(&mut []);
        if size as usize <= HEADER_LEN {
            return None;
        }
        let mut buffer = vec![0u8; size as usize];
        let written = fetch(&mut buffer);
        if written as usize <= HEADER_LEN || written > size {
            return None;
        }
        buffer.truncate(written as usize);
        let declared = u32::from_le_bytes(buffer[4..8].try_into().ok()?) as usize;
        buffer.drain(..HEADER_LEN);
        buffer.truncate(declared);
        Some(buffer)
    }
}

#[cfg(test)]
#[path = "tests/smbios.rs"]
mod tests;
