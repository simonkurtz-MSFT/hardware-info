//! Core and cache layout of the processor, from the data Windows returns for
//! `GetLogicalProcessorInformationEx`. The parser is pure so it can be tested
//! with hand-built buffers.

use std::collections::BTreeMap;

/// What a cache holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CacheKind {
    Data,
    Instruction,
    Unified,
}

impl CacheKind {
    /// Lowercase name used in the JSON output.
    pub const fn name(self) -> &'static str {
        match self {
            CacheKind::Data => "data",
            CacheKind::Instruction => "instruction",
            CacheKind::Unified => "unified",
        }
    }
}

/// Caches of one level, kind and size, such as the eight 32 KB L1 data caches
/// of a processor's efficiency cores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheGroup {
    pub level: u8,
    pub kind: CacheKind,
    pub size_bytes: u32,
    pub count: u32,
}

/// Cores that Windows rates with the same efficiency class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreGroup {
    /// Windows' relative efficiency class: a higher number means a core
    /// built for more performance and less efficiency.
    pub efficiency_class: u8,
    pub cores: u32,
    pub threads: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Topology {
    /// Highest efficiency class (the performance cores) first.
    pub core_groups: Vec<CoreGroup>,
    /// Ordered by level, then data, instruction and unified, then largest.
    pub caches: Vec<CacheGroup>,
}

impl Topology {
    pub fn cores(&self) -> u32 {
        self.core_groups.iter().map(|g| g.cores).sum()
    }

    pub fn threads(&self) -> u32 {
        self.core_groups.iter().map(|g| g.threads).sum()
    }
}

const RELATION_PROCESSOR_CORE: u32 = 0;
const RELATION_CACHE: u32 = 2;

/// Every record starts with its relationship and its size, 4 bytes each.
const RECORD_HEADER: usize = 8;

/// Offsets inside one record, which begins with the 8-byte header.
const CORE_EFFICIENCY_CLASS: usize = 9;
const CORE_GROUP_COUNT: usize = 30;
const CORE_GROUP_MASKS: usize = 32;
/// A group mask is a 64-bit affinity, a group number and padding.
const GROUP_AFFINITY_LEN: usize = 16;
const CACHE_LEVEL: usize = 8;
const CACHE_SIZE: usize = 12;
const CACHE_KIND: usize = 16;

fn u16_at(record: &[u8], offset: usize) -> Option<u16> {
    let bytes = record.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(record: &[u8], offset: usize) -> Option<u32> {
    let bytes = record.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Efficiency class and thread count of one core record.
fn core(record: &[u8]) -> Option<(u8, u32)> {
    let class = *record.get(CORE_EFFICIENCY_CLASS)?;
    let groups = usize::from(u16_at(record, CORE_GROUP_COUNT)?);
    let mut threads = 0;
    for index in 0..groups {
        let start = CORE_GROUP_MASKS + index * GROUP_AFFINITY_LEN;
        let mask = record.get(start..start + 8)?;
        threads += u64::from_le_bytes(mask.try_into().ok()?).count_ones();
    }
    Some((class, threads.max(1)))
}

/// Level, kind and size of one cache record. Trace caches are skipped.
fn cache(record: &[u8]) -> Option<(u8, CacheKind, u32)> {
    let level = *record.get(CACHE_LEVEL)?;
    let kind = match u32_at(record, CACHE_KIND)? {
        0 => CacheKind::Unified,
        1 => CacheKind::Instruction,
        2 => CacheKind::Data,
        _ => return None,
    };
    let size = u32_at(record, CACHE_SIZE)?;
    (level > 0 && size > 0).then_some((level, kind, size))
}

/// Parses the buffer that `GetLogicalProcessorInformationEx` filled for
/// `RelationAll`. A truncated or malformed buffer yields what was readable.
pub fn parse(buffer: &[u8]) -> Topology {
    // class -> (cores, threads)
    let mut classes: BTreeMap<u8, (u32, u32)> = BTreeMap::new();
    let mut caches: BTreeMap<(u8, CacheKind, u32), u32> = BTreeMap::new();

    let mut offset = 0;
    while let Some(header) = buffer.get(offset..offset + RECORD_HEADER) {
        let relationship = u32_at(header, 0).unwrap_or(u32::MAX);
        let size = u32_at(header, 4).unwrap_or(0) as usize;
        if size < RECORD_HEADER {
            break;
        }
        let Some(record) = buffer.get(offset..offset + size) else {
            break;
        };
        match relationship {
            RELATION_PROCESSOR_CORE => {
                if let Some((class, threads)) = core(record) {
                    let entry = classes.entry(class).or_default();
                    entry.0 += 1;
                    entry.1 += threads;
                }
            }
            RELATION_CACHE => {
                if let Some(key) = cache(record) {
                    *caches.entry(key).or_default() += 1;
                }
            }
            _ => {}
        }
        offset += size;
    }

    let core_groups = classes
        .into_iter()
        .rev()
        .map(|(efficiency_class, (cores, threads))| CoreGroup {
            efficiency_class,
            cores,
            threads,
        })
        .collect();
    let mut caches: Vec<CacheGroup> = caches
        .into_iter()
        .map(|((level, kind, size_bytes), count)| CacheGroup {
            level,
            kind,
            size_bytes,
            count,
        })
        .collect();
    caches.sort_by(|a, b| {
        (a.level, a.kind, std::cmp::Reverse(a.size_bytes)).cmp(&(
            b.level,
            b.kind,
            std::cmp::Reverse(b.size_bytes),
        ))
    });
    Topology {
        core_groups,
        caches,
    }
}

#[cfg(windows)]
pub use platform::read;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::ptr::null_mut;

    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationAll, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };

    use super::{Topology, parse};

    /// Reads the core and cache layout, or an empty layout when Windows does
    /// not provide it.
    pub fn read() -> Topology {
        let mut length: u32 = 0;
        // SAFETY: a null buffer with length 0 asks for the required size.
        unsafe { GetLogicalProcessorInformationEx(RelationAll, null_mut(), &mut length) };
        if length == 0 {
            return Topology::default();
        }
        // u64 elements keep the buffer 8-byte aligned, as the records require.
        let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
        // SAFETY: the buffer holds at least `length` writable bytes.
        let ok = unsafe {
            GetLogicalProcessorInformationEx(
                RelationAll,
                buffer
                    .as_mut_ptr()
                    .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
                &mut length,
            )
        };
        if ok == 0 {
            return Topology::default();
        }
        // SAFETY: Windows initialised the first `length` bytes of the buffer.
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize) };
        parse(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(relationship: u32, size: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; size];
        bytes[0..4].copy_from_slice(&relationship.to_le_bytes());
        bytes[4..8].copy_from_slice(&(size as u32).to_le_bytes());
        bytes
    }

    fn core_record(class: u8, mask: u64) -> Vec<u8> {
        let mut bytes = record(RELATION_PROCESSOR_CORE, 48);
        bytes[CORE_EFFICIENCY_CLASS] = class;
        bytes[CORE_GROUP_COUNT..CORE_GROUP_COUNT + 2].copy_from_slice(&1u16.to_le_bytes());
        bytes[CORE_GROUP_MASKS..CORE_GROUP_MASKS + 8].copy_from_slice(&mask.to_le_bytes());
        bytes
    }

    fn cache_record(level: u8, kind: u32, size: u32) -> Vec<u8> {
        let mut bytes = record(RELATION_CACHE, 48);
        bytes[CACHE_LEVEL] = level;
        bytes[CACHE_SIZE..CACHE_SIZE + 4].copy_from_slice(&size.to_le_bytes());
        bytes[CACHE_KIND..CACHE_KIND + 4].copy_from_slice(&kind.to_le_bytes());
        bytes
    }

    #[test]
    fn counts_cores_threads_and_efficiency_classes() {
        let buffer = [
            core_record(2, 0b11),
            core_record(2, 0b1100),
            core_record(1, 0b1_0000),
            core_record(1, 0b10_0000),
            core_record(1, 0b100_0000),
            core_record(0, 0b1000_0000),
        ]
        .concat();
        let topology = parse(&buffer);
        assert_eq!(
            topology.core_groups,
            [
                CoreGroup {
                    efficiency_class: 2,
                    cores: 2,
                    threads: 4
                },
                CoreGroup {
                    efficiency_class: 1,
                    cores: 3,
                    threads: 3
                },
                CoreGroup {
                    efficiency_class: 0,
                    cores: 1,
                    threads: 1
                },
            ]
        );
        assert_eq!(topology.cores(), 6);
        assert_eq!(topology.threads(), 8);
    }

    #[test]
    fn groups_equal_caches_and_orders_them() {
        let buffer = [
            cache_record(3, 0, 12 << 20),
            cache_record(2, 0, 2 << 20),
            cache_record(1, 2, 32 << 10),
            cache_record(1, 2, 48 << 10),
            cache_record(1, 2, 32 << 10),
            cache_record(1, 1, 64 << 10),
            cache_record(1, 3, 12 << 10),
            cache_record(2, 0, 2 << 20),
        ]
        .concat();
        let caches = parse(&buffer).caches;
        let summary: Vec<_> = caches
            .iter()
            .map(|c| (c.level, c.kind, c.size_bytes >> 10, c.count))
            .collect();
        assert_eq!(
            summary,
            [
                (1, CacheKind::Data, 48, 1),
                (1, CacheKind::Data, 32, 2),
                (1, CacheKind::Instruction, 64, 1),
                (2, CacheKind::Unified, 2048, 2),
                (3, CacheKind::Unified, 12288, 1),
            ]
        );
    }

    #[test]
    fn skips_other_relationships_and_reads_past_them() {
        let buffer = [record(3, 32), core_record(0, 1), record(1, 24)].concat();
        let topology = parse(&buffer);
        assert_eq!(topology.cores(), 1);
    }

    #[test]
    fn malformed_buffers_yield_what_was_readable() {
        assert_eq!(parse(&[]), Topology::default());
        assert_eq!(parse(&[0; 7]), Topology::default());
        let mut zero_size = core_record(0, 1);
        zero_size[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(parse(&zero_size), Topology::default());
        let mut truncated = [core_record(0, 1), core_record(0, 2)].concat();
        truncated.truncate(60);
        assert_eq!(parse(&truncated).cores(), 1);
    }
}
