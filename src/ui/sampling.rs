//! Worker-side polling and latest-sample mailbox. The window owns the thread,
//! wakeups and native notification; this module never accesses its HWND.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hardware_info::model::Snapshot;
use hardware_info::storage::StorageSnapshot;

use crate::dxcore;
use crate::process::ProcessMeter;
use crate::usage::ProcessUsage;

const STORAGE_REFRESH_INTERVAL: Duration = Duration::from_secs(300);

/// One sampling pass and this process's resource use.
pub(crate) struct Sample {
    pub(crate) snapshot: Snapshot,
    pub(crate) storage: StorageSnapshot,
    pub(crate) dxcore: dxcore::Snapshot,
    pub(crate) process: Option<ProcessUsage>,
}

/// The single-slot mailbox and controls shared by the window and worker.
pub(crate) struct Shared {
    pub(crate) latest: Mutex<Option<Sample>>,
    pub(crate) stop: AtomicBool,
    pub(crate) paused: AtomicBool,
    /// Seconds between samples; settings can change this while running.
    pub(crate) interval_secs: AtomicU32,
}

/// Poll until stopped, replacing stale unpublished readings before notifying
/// the window. A pause during a sensor read discards that pass.
pub(crate) fn run(
    shared: &Shared,
    logical_processors: u32,
    mut sample: impl FnMut() -> (Snapshot, dxcore::Snapshot),
    mut read_storage: impl FnMut() -> StorageSnapshot,
    mut notify: impl FnMut(),
) {
    let mut meter = ProcessMeter::new(logical_processors);
    let mut storage_snapshot = StorageSnapshot::default();
    let mut next_storage_refresh = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        if shared.paused.load(Ordering::Relaxed) {
            thread::park();
            // Do not average CPU use over time spent paused.
            meter.reset();
            continue;
        }
        let (snapshot, dxcore) = sample();
        // Native sensor calls cannot be canceled safely. If a pause began
        // during one, skip the remaining reads and wait before polling again.
        if shared.paused.load(Ordering::Relaxed) {
            continue;
        }
        if Instant::now() >= next_storage_refresh {
            storage_snapshot = read_storage();
            next_storage_refresh = Instant::now() + STORAGE_REFRESH_INTERVAL;
        }
        let process = meter.read();
        *shared.latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(Sample {
            snapshot,
            storage: storage_snapshot.clone(),
            dxcore,
            process,
        });
        notify();
        let seconds = shared.interval_secs.load(Ordering::Relaxed);
        thread::park_timeout(Duration::from_secs(u64::from(seconds)));
    }
}

#[cfg(test)]
#[path = "tests/sampling.rs"]
mod tests;
