//! Reads this program's own CPU time and memory, so the window can show what it
//! costs. It only queries the current process; no other process is opened.
#![allow(unsafe_code)]

use std::mem::{size_of, zeroed};
use std::time::Instant;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use crate::usage::{ProcessUsage, cpu_tenths, tenth_mb};

fn filetime_100ns(time: &FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Total CPU time (kernel plus user) of this process, in 100 ns units.
fn cpu_time_100ns() -> Option<u64> {
    // SAFETY: FILETIME is plain data; zero is a valid initial value.
    let mut ignored: FILETIME = unsafe { zeroed() };
    let (mut kernel, mut user) = (ignored, ignored);
    let mut exit = ignored;
    // SAFETY: the pseudo-handle from GetCurrentProcess needs no closing, and
    // every out-pointer refers to a live FILETIME.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut ignored,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then(|| filetime_100ns(&kernel) + filetime_100ns(&user))
}

/// Total and private working set of this process, in bytes. Both count only
/// pages in RAM right now; the private part excludes pages that other
/// processes share, such as the Windows libraries every program loads.
fn memory_bytes() -> Option<(u64, u64)> {
    // SAFETY: the counters are plain data; zero is a valid initial value.
    let mut counters: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { zeroed() };
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    // SAFETY: `counters` is writable for `cb` bytes, and the _EX2 layout begins
    // with the base structure the function is declared to take.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    };
    (ok != 0).then_some((
        counters.WorkingSetSize as u64,
        counters.PrivateWorkingSetSize as u64,
    ))
}

/// Raw current-process counters for the opt-in synthetic performance test.
#[cfg(test)]
pub(crate) fn measurement_counters() -> Option<(u64, u64)> {
    Some((cpu_time_100ns()?, memory_bytes()?.1))
}

/// Measures this process between successive calls to [`ProcessMeter::read`].
pub struct ProcessMeter {
    logical_processors: u32,
    last: Option<(Instant, u64)>,
}

impl ProcessMeter {
    pub fn new(logical_processors: u32) -> Self {
        Self {
            logical_processors,
            last: None,
        }
    }

    /// Forgets the previous reading, so the next CPU figure is not averaged
    /// over a long idle gap such as time spent minimized.
    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn read(&mut self) -> Option<ProcessUsage> {
        let (total, private) = memory_bytes()?;
        let now = Instant::now();
        let cpu = cpu_time_100ns();

        let cpu_tenths = match (self.last, cpu) {
            (Some((before, cpu_before)), Some(cpu_now)) => {
                let wall = u64::try_from(now.duration_since(before).as_nanos() / 100).ok()?;
                cpu_tenths(
                    cpu_now.saturating_sub(cpu_before),
                    wall,
                    self.logical_processors,
                )
            }
            _ => None,
        };
        self.last = cpu.map(|cpu_now| (now, cpu_now));

        Some(ProcessUsage {
            cpu_tenths,
            cpu_unavailable: cpu.is_none(),
            total_tenth_mb: tenth_mb(total),
            private_tenth_mb: tenth_mb(private),
        })
    }
}

#[cfg(test)]
#[path = "tests/process.rs"]
mod tests;
