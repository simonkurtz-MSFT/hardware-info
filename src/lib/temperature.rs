//! Temperature sensors, read from the Windows "Thermal Zone Information"
//! performance counters. These need no administrator rights and no driver.

use crate::model::{Group, Temperature};

/// Readings outside this range are treated as sentinels, not temperatures.
/// Firmware commonly reports 0 K or a fixed placeholder for absent sensors.
const MIN_PLAUSIBLE_C: f64 = -20.0;
const MAX_PLAUSIBLE_C: f64 = 150.0;

/// Name fragments that tie a thermal zone to a component, strongest first
/// within a path segment. Matched case-insensitively.
const NPU_NAMES: [&str; 2] = ["npu", "vpu"];
const GPU_NAMES: [&str; 3] = ["gpu", "gfx", "vga"];
const CPU_NAMES: [&str; 1] = ["cpu"];

/// Decides which component a thermal zone belongs to, using only the
/// firmware's own name for it. Windows does not say what a zone measures, so
/// anything the name does not identify stays in [`Group::System`]; this never
/// guesses from position or value.
///
/// Each path segment is checked from the zone's own name outward, so
/// `\_SB.PCI0.GFX0.TZ01` is a GPU zone because it sits under `GFX0`.
pub fn classify(instance: &str) -> Group {
    instance
        .rsplit(['.', '\\'])
        .filter(|segment| !segment.is_empty())
        .find_map(|segment| {
            let segment = segment.to_lowercase();
            let has = |names: &[&str]| names.iter().any(|name| segment.contains(name));
            if has(&NPU_NAMES) {
                Some(Group::Npu)
            } else if has(&GPU_NAMES) {
                Some(Group::Gpu)
            } else if has(&CPU_NAMES) {
                Some(Group::Cpu)
            } else {
                None
            }
        })
        .unwrap_or(Group::System)
}

/// Converts a raw "High Precision Temperature" value (tenths of a kelvin).
pub fn celsius_from_decikelvin(raw: f64) -> Option<f64> {
    if !raw.is_finite() || raw <= 0.0 {
        return None;
    }
    let celsius = raw / 10.0 - 273.15;
    (MIN_PLAUSIBLE_C..=MAX_PLAUSIBLE_C)
        .contains(&celsius)
        .then_some(celsius)
}

/// Short display label for a thermal zone instance: the last path segment,
/// uppercased (`\_SB.TZ01` becomes `TZ01`).
pub fn label_from_instance(instance: &str) -> String {
    let trimmed = instance.trim().trim_start_matches('\\');
    let last = trimmed.rsplit(['.', '\\']).next().unwrap_or(trimmed);
    last.to_uppercase()
}

/// Builds the display list from raw `(instance, decikelvin)` pairs: converts
/// units, drops aggregate entries, sorts, and keeps labels unique.
pub fn build_temperatures(raw: impl IntoIterator<Item = (String, f64)>) -> Vec<Temperature> {
    let mut items: Vec<Temperature> = raw
        .into_iter()
        .filter(|(instance, _)| !instance.eq_ignore_ascii_case("_Total"))
        .map(|(instance, value)| Temperature {
            label: label_from_instance(&instance),
            celsius: celsius_from_decikelvin(value),
            group: classify(&instance),
            id: instance,
        })
        .collect();

    // Sorting by label keeps each group's sensors in a stable order.
    items.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.id.cmp(&b.id)));

    // Labels collide when different parents contain the same leaf name.
    let duplicated: Vec<String> = items
        .windows(2)
        .filter(|pair| pair[0].label == pair[1].label)
        .map(|pair| pair[0].label.clone())
        .collect();
    for item in &mut items {
        if duplicated.contains(&item.label) {
            item.label = item.id.trim_start_matches('\\').to_uppercase();
        }
    }
    items
}

#[cfg(windows)]
pub use platform::ThermalZones;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::Performance::{
        PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
        PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
        PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };

    use crate::win::{string_from_wide_ptr, wide};

    pub(super) const PDH_SUCCESS: u32 = 0;
    pub(super) const HIGH_PRECISION_PATH: &str =
        "\\Thermal Zone Information(*)\\High Precision Temperature";
    // Whole kelvin; available on every supported Windows version.
    pub(super) const KELVIN_PATH: &str = "\\Thermal Zone Information(*)\\Temperature";

    /// An open PDH query over all thermal zones. The query only reads local
    /// performance data; no remote data source is ever specified.
    pub struct ThermalZones {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        /// Multiplier that converts the counter's unit to tenths of a kelvin.
        to_decikelvin: f64,
        buffer: Vec<u64>,
    }

    impl ThermalZones {
        pub fn open() -> Result<Self, String> {
            Self::open_with(Self::open_query, add_counter)
        }

        pub(super) fn open_with(
            open: impl FnOnce() -> Result<PDH_HQUERY, u32>,
            add: impl Fn(PDH_HQUERY, &str) -> Result<PDH_HCOUNTER, u32>,
        ) -> Result<Self, String> {
            let query = open().map_err(|status| format!("PdhOpenQuery failed (0x{status:08X})"))?;

            let (counter, to_decikelvin) = match select_counter(|path| add(query, path)) {
                Ok(selected) => selected,
                Err(status) => {
                    // SAFETY: `query` was opened above and is not used again.
                    unsafe { PdhCloseQuery(query) };
                    return Err(format!(
                        "thermal zone counters unavailable (0x{status:08X})"
                    ));
                }
            };

            Ok(Self {
                query,
                counter,
                to_decikelvin,
                buffer: Vec::new(),
            })
        }

        pub(super) fn open_query() -> Result<PDH_HQUERY, u32> {
            let mut query: PDH_HQUERY = null_mut();
            // SAFETY: null selects the local machine and query is a writable out-pointer.
            let status = unsafe { PdhOpenQueryW(null(), 0, &mut query) };
            if status == PDH_SUCCESS {
                Ok(query)
            } else {
                Err(status)
            }
        }

        /// Returns `(instance name, tenths of a kelvin)` for every zone.
        pub fn read(&mut self) -> Result<Vec<(String, f64)>, String> {
            let query = self.query;
            let counter = self.counter;
            // SAFETY: the query and counter are live. PDH initializes the
            // returned items and their names; collect_array bounds the buffer.
            unsafe {
                read_zones(
                    &mut self.buffer,
                    self.to_decikelvin,
                    &|| PdhCollectQueryData(query),
                    &mut |size, count, items| {
                        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, size, count, items)
                    },
                )
            }
        }
    }

    type ArrayQuery<'a> =
        dyn FnMut(&mut u32, &mut u32, *mut PDH_FMT_COUNTERVALUE_ITEM_W) -> u32 + 'a;

    // On a successful fill `query` must initialize the returned items as
    // PDH_FMT_DOUBLE values with valid names for the duration of this call.
    pub(super) unsafe fn read_zones(
        buffer: &mut Vec<u64>,
        to_decikelvin: f64,
        collect: &dyn Fn() -> u32,
        query: &mut ArrayQuery<'_>,
    ) -> Result<Vec<(String, f64)>, String> {
        let status = collect();
        if status != PDH_SUCCESS {
            return Err(format!("PdhCollectQueryData failed (0x{status:08X})"));
        }
        let count = collect_array(buffer, query)?;
        if count == 0 {
            return Ok(Vec::new());
        }

        // SAFETY: on success PDH filled `count` items at the start of the
        // buffer; their name pointers refer to strings later in the same
        // buffer, which outlives this borrow.
        let items = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count)
        };

        let mut readings = Vec::with_capacity(items.len());
        for item in items {
            let status = item.FmtValue.CStatus;
            if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            // SAFETY: PDH_FMT_DOUBLE was requested, so `doubleValue` is the
            // active union member; `szName` is a NUL-terminated string.
            let (name, value) = unsafe {
                (
                    string_from_wide_ptr(item.szName),
                    item.FmtValue.Anonymous.doubleValue,
                )
            };
            readings.push((name, value * to_decikelvin));
        }
        Ok(readings)
    }

    pub(super) fn select_counter<T>(
        mut add: impl FnMut(&str) -> Result<T, u32>,
    ) -> Result<(T, f64), u32> {
        add(HIGH_PRECISION_PATH)
            .map(|counter| (counter, 1.0))
            .or_else(|_| add(KELVIN_PATH).map(|counter| (counter, 10.0)))
    }

    pub(super) fn collect_array(
        buffer: &mut Vec<u64>,
        query: &mut ArrayQuery<'_>,
    ) -> Result<usize, String> {
        let error = |status| format!("PdhGetFormattedCounterArray failed (0x{status:08X})");
        let (mut size, mut count) = (0, 0);
        match query(&mut size, &mut count, null_mut()) {
            PDH_MORE_DATA => {}
            PDH_SUCCESS => return Ok(0),
            status => return Err(error(status)),
        }
        // u64 elements keep the buffer suitably aligned for the native items.
        let capacity = size as usize;
        if capacity < size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() {
            return Err("Thermal zone counter array buffer is too small for an item".into());
        }
        buffer.resize(capacity.div_ceil(8), 0);
        let status = query(&mut size, &mut count, buffer.as_mut_ptr().cast());
        if status != PDH_SUCCESS {
            return Err(error(status));
        }
        let count = count as usize;
        if count > capacity / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() {
            return Err("Thermal zone counter array exceeds the reported buffer size".into());
        }
        Ok(count)
    }

    impl Drop for ThermalZones {
        fn drop(&mut self) {
            // SAFETY: the query handle is owned by `self` and closed once.
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    pub(super) fn add_counter(query: PDH_HQUERY, path: &str) -> Result<PDH_HCOUNTER, u32> {
        let path = wide(path);
        let mut counter: PDH_HCOUNTER = null_mut();
        // SAFETY: `path` is NUL-terminated and outlives the call.
        let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
        if status == PDH_SUCCESS {
            Ok(counter)
        } else {
            Err(status)
        }
    }
}

#[cfg(all(test, windows))]
#[path = "tests/thermal_pdh.rs"]
#[allow(unsafe_code)]
mod thermal_pdh_tests;

#[cfg(test)]
#[path = "tests/temperature.rs"]
mod tests;
