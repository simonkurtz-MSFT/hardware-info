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

// Positive tests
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

#[cfg(windows)]
#[test]
fn native_topology_buffer_parses_only_the_reported_bytes() {
    let record = core_record(2, 0b11);
    let topology = super::platform::read_with(&mut |buffer, length| {
        if let Some(words) = buffer {
            assert_eq!(*length, record.len() as u32 + 8);
            for (word, bytes) in words.iter_mut().zip(record.chunks_exact(8)) {
                *word = u64::from_le_bytes(bytes.try_into().unwrap());
            }
            *length = record.len() as u32;
            1
        } else {
            assert_eq!(*length, 0);
            *length = record.len() as u32 + 8;
            0
        }
    });
    assert_eq!(topology.cores(), 1);
    assert_eq!(topology.threads(), 2);
}

// Negative tests
#[cfg(windows)]
#[test]
fn topology_does_not_parse_failed_or_oversized_native_responses() {
    assert_eq!(
        super::platform::read_with(&mut |buffer, _| {
            assert!(buffer.is_none(), "empty size must not trigger a fill");
            0
        }),
        Topology::default()
    );
    for status in [0, 1] {
        assert_eq!(
            super::platform::read_with(&mut |buffer, length| {
                if buffer.is_some() {
                    *length += 1;
                    status
                } else {
                    *length = 48;
                    0
                }
            }),
            Topology::default()
        );
    }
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

#[test]
fn skips_invalid_record_bodies_without_losing_later_records() {
    let mut incomplete_group = core_record(7, 1);
    incomplete_group[CORE_GROUP_COUNT..CORE_GROUP_COUNT + 2].copy_from_slice(&2u16.to_le_bytes());
    let buffer = [
        record(RELATION_PROCESSOR_CORE, CORE_GROUP_COUNT),
        incomplete_group,
        record(RELATION_CACHE, CACHE_KIND),
        cache_record(0, 0, 1024),
        cache_record(1, 2, 0),
        core_record(2, 3),
        cache_record(2, 0, 2048),
    ]
    .concat();
    let topology = parse(&buffer);
    assert_eq!(topology.cores(), 1);
    assert_eq!(topology.threads(), 2);
    assert_eq!(topology.caches.len(), 1);
    assert_eq!(topology.caches[0].size_bytes, 2048);
}
