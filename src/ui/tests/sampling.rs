use super::*;
use std::cell::Cell;

fn shared() -> Shared {
    Shared {
        latest: Mutex::new(None),
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        interval_secs: AtomicU32::new(1),
    }
}

// Positive tests
#[test]
fn worker_replaces_unconsumed_samples_and_reuses_storage() {
    let shared = shared();
    let samples = Cell::new(0);
    let storage_reads = Cell::new(0);
    let notifications = Cell::new(0);
    run(
        &shared,
        1,
        || {
            samples.set(samples.get() + 1);
            (
                Snapshot {
                    cpu_mhz: Some(samples.get()),
                    ..Snapshot::default()
                },
                dxcore::Snapshot::default(),
            )
        },
        || {
            storage_reads.set(storage_reads.get() + 1);
            StorageSnapshot::default()
        },
        || {
            notifications.set(notifications.get() + 1);
            if notifications.get() == 2 {
                shared.stop.store(true, Ordering::Relaxed);
            }
            thread::current().unpark();
        },
    );
    assert_eq!(storage_reads.get(), 1);
    assert_eq!(notifications.get(), 2);
    assert_eq!(
        shared
            .latest
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .snapshot
            .cpu_mhz,
        Some(2)
    );
}

// Negative tests
#[test]
fn pause_during_sensor_read_discards_the_pass_without_notifying() {
    let shared = shared();
    run(
        &shared,
        1,
        || {
            shared.paused.store(true, Ordering::Relaxed);
            shared.stop.store(true, Ordering::Relaxed);
            (Snapshot::default(), dxcore::Snapshot::default())
        },
        || panic!("storage must not be read after a pause"),
        || panic!("a discarded pass must not notify"),
    );
    assert!(shared.latest.lock().unwrap().is_none());
}
