//! Live readings that change while the program runs: the processor's current
//! speed and the physical memory in use. Both come from local Windows
//! counters and need no administrator rights.
#![allow(unsafe_code)]

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::model::MemoryUse;
use crate::win::wide;

const PDH_SUCCESS: u32 = 0;
/// Lets a percentage counter exceed 100, which "% Processor Performance"
/// does while the processor boosts. Not exported by `windows-sys`.
const PDH_FMT_NOCAP100: u32 = 0x0000_8000;
const FREQUENCY_PATH: &str = "\\Processor Information(_Total)\\Processor Frequency";
const PERFORMANCE_PATH: &str = "\\Processor Information(_Total)\\% Processor Performance";

/// Speeds outside this range are not a plausible processor clock.
const PLAUSIBLE_MHZ: std::ops::RangeInclusive<f64> = 100.0..=10_000.0;

/// The current speed: the nominal frequency scaled by the performance
/// percentage, which exceeds 100 while the processor boosts. This is how
/// Windows' own Task Manager derives its speed.
pub fn effective_mhz(frequency_mhz: f64, performance_percent: f64) -> Option<u32> {
    let mhz = frequency_mhz * performance_percent / 100.0;
    (mhz.is_finite() && PLAUSIBLE_MHZ.contains(&mhz)).then(|| mhz.round() as u32)
}

/// An open PDH query for the processor's current speed. It only reads local
/// performance data; no remote data source is ever specified.
pub struct ProcessorClock {
    query: PDH_HQUERY,
    frequency: PDH_HCOUNTER,
    performance: PDH_HCOUNTER,
}

impl ProcessorClock {
    /// Opens the counters, or returns `None` when Windows does not offer
    /// them. The performance counter is a rate, so the first
    /// [`ProcessorClock::read`] after a long pause is the first that can
    /// succeed.
    pub fn open() -> Option<Self> {
        let mut query: PDH_HQUERY = null_mut();
        // SAFETY: a null data source selects the local machine; `query` is a
        // valid out-pointer.
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != PDH_SUCCESS {
            return None;
        }
        let frequency = add_counter(query, FREQUENCY_PATH);
        let performance = add_counter(query, PERFORMANCE_PATH);
        let (Some(frequency), Some(performance)) = (frequency, performance) else {
            // SAFETY: `query` was opened above and is not used again.
            unsafe { PdhCloseQuery(query) };
            return None;
        };
        // SAFETY: `query` is a live query handle. This first collection only
        // primes the rate counter.
        unsafe { PdhCollectQueryData(query) };
        Some(Self {
            query,
            frequency,
            performance,
        })
    }

    /// The current speed in MHz, or `None` while the counters have no
    /// valid pair of samples yet.
    pub fn read(&mut self) -> Option<u32> {
        // SAFETY: `self.query` is a live query handle.
        if unsafe { PdhCollectQueryData(self.query) } != PDH_SUCCESS {
            return None;
        }
        effective_mhz(value(self.frequency)?, value(self.performance)?)
    }
}

impl Drop for ProcessorClock {
    fn drop(&mut self) {
        // SAFETY: the query handle is owned by `self` and closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn add_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let path = wide(path);
    let mut counter: PDH_HCOUNTER = null_mut();
    // SAFETY: `path` is NUL-terminated and outlives the call.
    let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
    (status == PDH_SUCCESS).then_some(counter)
}

/// The counter's value, uncapped at 100, when it holds valid data.
fn value(counter: PDH_HCOUNTER) -> Option<f64> {
    // SAFETY: PDH_FMT_COUNTERVALUE is plain data; zero is a valid value.
    let mut formatted: PDH_FMT_COUNTERVALUE = unsafe { std::mem::zeroed() };
    // SAFETY: `counter` is live and `formatted` is a valid out-pointer.
    let status = unsafe {
        PdhGetFormattedCounterValue(
            counter,
            PDH_FMT_DOUBLE | PDH_FMT_NOCAP100,
            null_mut(),
            &mut formatted,
        )
    };
    if status != PDH_SUCCESS
        || (formatted.CStatus != PDH_CSTATUS_VALID_DATA
            && formatted.CStatus != PDH_CSTATUS_NEW_DATA)
    {
        return None;
    }
    // SAFETY: PDH_FMT_DOUBLE was requested, so `doubleValue` is the active
    // union member.
    Some(unsafe { formatted.Anonymous.doubleValue })
}

/// Physical memory in use right now.
pub fn memory_use() -> Option<MemoryUse> {
    // SAFETY: MEMORYSTATUSEX is plain data; zero is a valid initial value.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `status` is a valid out-pointer with its length field set.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    MemoryUse::from_bytes(status.ullTotalPhys, status.ullAvailPhys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_scales_with_the_performance_percentage() {
        assert_eq!(effective_mhz(2400.0, 100.0), Some(2400));
        assert_eq!(effective_mhz(2400.0, 50.0), Some(1200));
        assert_eq!(effective_mhz(2400.0, 187.5), Some(4500), "boost");
    }

    #[test]
    fn implausible_speeds_read_as_absent() {
        assert_eq!(effective_mhz(0.0, 100.0), None);
        assert_eq!(effective_mhz(2400.0, 0.0), None);
        assert_eq!(effective_mhz(2400.0, f64::NAN), None);
        assert_eq!(effective_mhz(5000.0, 400.0), None);
    }

    #[test]
    fn reads_the_system_memory() {
        let reading = memory_use().expect("Windows reports memory use");
        assert!(reading.total_mb > 0);
        assert!(reading.used_mb <= reading.total_mb);
    }
}
