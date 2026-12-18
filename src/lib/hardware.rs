//! Static hardware details read once at startup: processor, memory modules
//! and mainboard. These complement the names in [`crate::model::SystemInfo`].
//!
//! Nothing here identifies the machine or its owner. Serial numbers, asset
//! tags, UUIDs and network or account names are never read; see
//! [`crate::smbios`] for how the firmware table is filtered.

use crate::device::{clean_text, looks_like_placeholder};
use crate::smbios::MemoryModule;
use crate::topology::Topology;

/// The processor, beyond its marketing name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Processor {
    /// Vendor string from the processor's identification, such as
    /// `GenuineIntel`.
    pub vendor: Option<String>,
    /// Family, model and stepping as Windows words them.
    pub identification: Option<String>,
    /// Nominal speed Windows reports for the first processor, in MHz.
    pub base_mhz: Option<u32>,
    /// Highest speed the firmware says the processor supports, in MHz.
    pub max_mhz: Option<u32>,
    /// External clock the firmware reports, in MHz.
    pub external_mhz: Option<u32>,
    pub topology: Topology,
    /// Instruction-set extensions the processor supports.
    pub instruction_sets: Vec<&'static str>,
}

/// The mainboard and its firmware.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Board {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub version: Option<String>,
    pub bios_vendor: Option<String>,
    pub bios_version: Option<String>,
    pub bios_date: Option<String>,
}

impl Board {
    /// Builds a [`Board`] from the firmware strings that `read` returns for
    /// the registry value names `BaseBoardManufacturer`, `BaseBoardProduct`,
    /// `BaseBoardVersion`, `BIOSVendor`, `BIOSVersion` and `BIOSReleaseDate`.
    /// Empty values and unfilled factory templates read as absent.
    pub fn from_firmware(read: impl Fn(&str) -> Option<String>) -> Self {
        let field = |name: &str| {
            read(name)
                .and_then(|text| clean_text(&text))
                .filter(|text| !looks_like_placeholder(text))
        };
        Self {
            manufacturer: field("BaseBoardManufacturer"),
            model: field("BaseBoardProduct"),
            version: field("BaseBoardVersion"),
            bios_vendor: field("BIOSVendor"),
            bios_version: field("BIOSVersion"),
            bios_date: field("BIOSReleaseDate"),
        }
    }
}

/// Details of the machine that do not change while the program runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hardware {
    pub processor: Processor,
    /// Memory slots and soldered devices, in firmware order.
    pub memory: Vec<MemoryModule>,
    pub board: Board,
}

/// Instruction-set extensions this processor supports, in a fixed order.
#[cfg(target_arch = "x86_64")]
pub fn instruction_sets() -> Vec<&'static str> {
    use std::arch::is_x86_feature_detected as has;
    [
        ("SSE4.2", has!("sse4.2")),
        ("AVX", has!("avx")),
        ("AVX2", has!("avx2")),
        ("FMA", has!("fma")),
        ("AES", has!("aes")),
        ("SHA", has!("sha")),
        ("AVX-VNNI", has!("avxvnni")),
        ("AVX-512", has!("avx512f")),
    ]
    .into_iter()
    .filter_map(|(name, present)| present.then_some(name))
    .collect()
}

/// Instruction-set extensions this processor supports, in a fixed order.
#[cfg(target_arch = "aarch64")]
pub fn instruction_sets() -> Vec<&'static str> {
    use std::arch::is_aarch64_feature_detected as has;
    [
        ("NEON", has!("neon")),
        ("AES", has!("aes")),
        ("SHA2", has!("sha2")),
        ("SHA3", has!("sha3")),
        ("CRC32", has!("crc")),
        ("LSE", has!("lse")),
        ("DotProd", has!("dotprod")),
        ("FP16", has!("fp16")),
    ]
    .into_iter()
    .filter_map(|(name, present)| present.then_some(name))
    .collect()
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub fn instruction_sets() -> Vec<&'static str> {
    Vec::new()
}

#[cfg(windows)]
pub use platform::detect;

#[cfg(windows)]
mod platform {
    use super::{Board, Hardware, Processor, instruction_sets};
    use crate::device::clean_text;
    use crate::win::{local_machine_dword, local_machine_string};
    use crate::{smbios, topology};

    const CPU_KEY: &str = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";
    const FIRMWARE_KEY: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";

    /// Reads the static hardware details. Every part that cannot be read is
    /// left empty; nothing is guessed.
    pub fn detect() -> Hardware {
        let firmware = smbios::read();
        let cpu = |name: &str| local_machine_string(CPU_KEY, name).and_then(|t| clean_text(&t));
        let processor_firmware = firmware.processor.unwrap_or_default();
        Hardware {
            processor: Processor {
                vendor: cpu("VendorIdentifier"),
                identification: cpu("Identifier"),
                base_mhz: local_machine_dword(CPU_KEY, "~MHz").filter(|&mhz| mhz > 0),
                max_mhz: processor_firmware.max_mhz,
                external_mhz: processor_firmware.external_mhz,
                topology: topology::read(),
                instruction_sets: instruction_sets(),
            },
            memory: firmware.modules,
            board: Board::from_firmware(|name| local_machine_string(FIRMWARE_KEY, name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_reads_every_field_and_tidies_the_text() {
        let board = Board::from_firmware(|name| {
            Some(match name {
                "BaseBoardManufacturer" => "  Contoso \u{0}".into(),
                "BaseBoardProduct" => "Board  7".into(),
                "BaseBoardVersion" => "A1".into(),
                "BIOSVendor" => "Contoso Firmware".into(),
                "BIOSVersion" => "1.2.3".into(),
                "BIOSReleaseDate" => "01/02/2026".into(),
                _ => return None,
            })
        });
        assert_eq!(board.manufacturer.as_deref(), Some("Contoso"));
        assert_eq!(board.model.as_deref(), Some("Board 7"));
        assert_eq!(board.version.as_deref(), Some("A1"));
        assert_eq!(board.bios_vendor.as_deref(), Some("Contoso Firmware"));
        assert_eq!(board.bios_version.as_deref(), Some("1.2.3"));
        assert_eq!(board.bios_date.as_deref(), Some("01/02/2026"));
    }

    #[test]
    fn board_drops_empty_values_and_factory_templates() {
        let board = Board::from_firmware(|name| match name {
            "BaseBoardManufacturer" => Some("   ".into()),
            "BaseBoardProduct" => Some("Default string".into()),
            "BaseBoardVersion" => Some("Not Applicable".into()),
            "BIOSVendor" => Some("Contoso Firmware".into()),
            _ => None,
        });
        assert_eq!(board.manufacturer, None);
        assert_eq!(board.model, None);
        assert_eq!(board.version, None);
        assert_eq!(board.bios_vendor.as_deref(), Some("Contoso Firmware"));
        assert_eq!(board.bios_version, None);
    }
}
