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
        read_with(&mut |buffer, length| {
            let pointer = buffer.map_or(null_mut(), |words| {
                words
                    .as_mut_ptr()
                    .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
            });
            // SAFETY: the probe supplies a null pointer and zero length; the
            // fill supplies an aligned buffer with at least `*length` bytes.
            unsafe { GetLogicalProcessorInformationEx(RelationAll, pointer, length) }
        })
    }

    type Query<'a> = dyn FnMut(Option<&mut [u64]>, &mut u32) -> i32 + 'a;

    pub(super) fn read_with(query: &mut Query<'_>) -> Topology {
        let mut length: u32 = 0;
        query(None, &mut length);
        if length == 0 {
            return Topology::default();
        }
        // u64 elements keep the buffer 8-byte aligned, as the records require.
        let capacity = length;
        let mut buffer = vec![0u64; (capacity as usize).div_ceil(8)];
        if query(Some(&mut buffer), &mut length) == 0 || length > capacity {
            return Topology::default();
        }
        // SAFETY: the initialized u64 buffer contains at least `length`
        // bytes, and the byte view is valid until `buffer` is dropped.
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize) };
        parse(bytes)
    }
}

#[cfg(test)]
#[path = "tests/topology.rs"]
mod tests;
