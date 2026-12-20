use super::*;

const GB: u64 = 1024 * 1024 * 1024;

// Positive tests
#[test]
fn memory_use_rounds_to_a_hundred_megabytes() {
    let reading = MemoryUse::from_bytes(16 * GB, 16 * GB - 9_437_000_000).unwrap();
    assert_eq!(reading.total_mb, 16400);
    assert_eq!(reading.used_mb, 9000);
    assert_eq!(reading.percent(), 54);
}

#[test]
fn small_changes_do_not_change_the_reading() {
    let a = MemoryUse::from_bytes(16 * GB, 7 * GB).unwrap();
    let b = MemoryUse::from_bytes(16 * GB, 7 * GB - 20 * 1024 * 1024).unwrap();
    assert_eq!(a, b);
}

#[test]
fn live_readings_alone_are_not_a_structural_change() {
    let base = Snapshot {
        fans: vec![Fan {
            label: "ACPI fan 1".into(),
            rpm: Some(2000),
        }],
        ..Snapshot::default()
    };
    let live = Snapshot {
        cpu_mhz: Some(2400),
        memory: MemoryUse::from_bytes(16 * GB, 8 * GB),
        ..base.clone()
    };
    assert_ne!(base, live);
    assert!(!base.differs_beyond_live(&live));

    let mut faster = base.clone();
    faster.fans[0].rpm = Some(3000);
    assert!(base.differs_beyond_live(&faster));
    let warned = Snapshot {
        warnings: vec!["w".into()],
        ..base.clone()
    };
    assert!(base.differs_beyond_live(&warned));
}

// Negative tests
#[test]
fn memory_use_rejects_impossible_counts() {
    assert_eq!(MemoryUse::from_bytes(0, 0), None);
    assert_eq!(MemoryUse::from_bytes(GB, 2 * GB), None);
    let all_used = MemoryUse::from_bytes(GB, 0).unwrap();
    assert_eq!(all_used.percent(), 100);
}
