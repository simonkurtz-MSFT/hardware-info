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
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::Performance::{
        PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
        PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
        PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };

    use crate::win::{string_from_wide_ptr, wide};

    const PDH_SUCCESS: u32 = 0;
    const HIGH_PRECISION_PATH: &str = "\\Thermal Zone Information(*)\\High Precision Temperature";
    // Whole kelvin; available on every supported Windows version.
    const KELVIN_PATH: &str = "\\Thermal Zone Information(*)\\Temperature";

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
            let mut query: PDH_HQUERY = null_mut();
            // SAFETY: a null data source selects the local machine; `query` is a
            // valid out-pointer.
            let status = unsafe { PdhOpenQueryW(null(), 0, &mut query) };
            if status != PDH_SUCCESS {
                return Err(format!("PdhOpenQuery failed (0x{status:08X})"));
            }

            let (counter, to_decikelvin) = match add_counter(query, HIGH_PRECISION_PATH) {
                Ok(counter) => (counter, 1.0),
                Err(_) => match add_counter(query, KELVIN_PATH) {
                    Ok(counter) => (counter, 10.0),
                    Err(status) => {
                        // SAFETY: `query` was opened above and is not used again.
                        unsafe { PdhCloseQuery(query) };
                        return Err(format!(
                            "thermal zone counters unavailable (0x{status:08X})"
                        ));
                    }
                },
            };

            Ok(Self {
                query,
                counter,
                to_decikelvin,
                buffer: Vec::new(),
            })
        }

        /// Returns `(instance name, tenths of a kelvin)` for every zone.
        pub fn read(&mut self) -> Result<Vec<(String, f64)>, String> {
            // SAFETY: `self.query` is a live query handle.
            let status = unsafe { PdhCollectQueryData(self.query) };
            if status != PDH_SUCCESS {
                return Err(format!("PdhCollectQueryData failed (0x{status:08X})"));
            }

            let mut size: u32 = 0;
            let mut count: u32 = 0;
            // SAFETY: a null buffer with size 0 asks PDH for the required size.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    null_mut(),
                )
            };
            if status != PDH_MORE_DATA {
                return if status == PDH_SUCCESS {
                    Ok(Vec::new())
                } else {
                    Err(format!(
                        "PdhGetFormattedCounterArray failed (0x{status:08X})"
                    ))
                };
            }

            // u64 elements keep the buffer 8-byte aligned for the item struct.
            self.buffer.resize((size as usize).div_ceil(8), 0);
            // SAFETY: the buffer is at least `size` bytes and suitably aligned.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    self.buffer
                        .as_mut_ptr()
                        .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                )
            };
            if status != PDH_SUCCESS {
                return Err(format!(
                    "PdhGetFormattedCounterArray failed (0x{status:08X})"
                ));
            }

            // SAFETY: on success PDH filled `count` items at the start of the
            // buffer; their name pointers refer to strings later in the same
            // buffer, which outlives this borrow.
            let items = unsafe {
                std::slice::from_raw_parts(
                    self.buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                    count as usize,
                )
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
                readings.push((name, value * self.to_decikelvin));
            }
            Ok(readings)
        }
    }

    impl Drop for ThermalZones {
        fn drop(&mut self) {
            // SAFETY: the query handle is owned by `self` and closed once.
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    fn add_counter(query: PDH_HQUERY, path: &str) -> Result<PDH_HCOUNTER, u32> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(instance: &str, raw: f64) -> (String, f64) {
        (instance.to_string(), raw)
    }

    #[test]
    fn converts_tenths_of_kelvin_to_celsius() {
        let celsius = celsius_from_decikelvin(3278.0).expect("plausible reading");
        assert!((celsius - 54.65).abs() < 1e-9);
    }

    #[test]
    fn rejects_zero_sentinel_and_implausible_values() {
        assert_eq!(celsius_from_decikelvin(0.0), None);
        assert_eq!(celsius_from_decikelvin(2330.0), None, "-40 C placeholder");
        assert_eq!(celsius_from_decikelvin(12000.0), None, "927 C");
        assert_eq!(celsius_from_decikelvin(f64::NAN), None);
    }

    #[test]
    fn accepts_the_plausible_range_edges() {
        assert!(celsius_from_decikelvin((MIN_PLAUSIBLE_C + 273.15) * 10.0 + 0.1).is_some());
        assert!(celsius_from_decikelvin((MAX_PLAUSIBLE_C + 273.15) * 10.0 - 0.1).is_some());
        assert_eq!(
            celsius_from_decikelvin((MAX_PLAUSIBLE_C + 273.15) * 10.0 + 1.0),
            None
        );
    }

    #[test]
    fn labels_use_the_last_path_segment_in_uppercase() {
        assert_eq!(label_from_instance("\\_SB.TZ01"), "TZ01");
        assert_eq!(label_from_instance("\\_sb.pci0.ec0.tz0a"), "TZ0A");
        assert_eq!(label_from_instance("tpol"), "TPOL");
    }

    #[test]
    fn builds_sorted_list_with_unavailable_readings_kept() {
        let list = build_temperatures([
            pair("\\_SB.TZ02", 3364.0),
            pair("\\_SB.TZ01", 3278.0),
            pair("TPOL", 0.0),
            pair("_Total", 3000.0),
        ]);
        let labels: Vec<_> = list.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["TPOL", "TZ01", "TZ02"]);
        assert_eq!(list[0].celsius, None);
        assert!(list[1].celsius.is_some());
    }

    #[test]
    fn disambiguates_colliding_labels_with_the_full_instance() {
        let list = build_temperatures([
            pair("\\_SB.PCI0.TZ01", 3000.0),
            pair("\\_SB.PCI1.TZ01", 3100.0),
            pair("\\_SB.TZ02", 3200.0),
        ]);
        let labels: Vec<_> = list.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["_SB.PCI0.TZ01", "_SB.PCI1.TZ01", "TZ02"]);
    }

    #[test]
    fn classifies_a_zone_only_when_its_firmware_name_says_so() {
        for (instance, group) in [
            ("\\_TZ.CPUZ", Group::Cpu),
            ("\\_SB.PCI0.LPCB.EC0.TCPU", Group::Cpu),
            ("\\_TZ.GFXZ", Group::Gpu),
            ("\\_SB.PCI0.GFX0.TZ01", Group::Gpu),
            ("\\_SB.PCI0.PEG0.VGA_.TZ00", Group::Gpu),
            ("\\_TZ.NPU0", Group::Npu),
            ("\\_SB.PCI0.VPU_.TZ01", Group::Npu),
        ] {
            assert_eq!(classify(instance), group, "{instance}");
        }
    }

    #[test]
    fn unidentified_zones_stay_in_the_system_group() {
        for instance in [
            "\\_SB.TZ01",
            "\\_TZ.THRM",
            "\\_SB.PCI0.LPCB.EC0.SKIN",
            "\\_TZ.BATZ",
            "tpol",
            "",
        ] {
            assert_eq!(classify(instance), Group::System, "{instance}");
        }
    }

    #[test]
    fn the_zones_own_name_wins_over_its_parents() {
        assert_eq!(classify("\\_SB.CPU0.GPUZ"), Group::Gpu);
        assert_eq!(classify("\\_SB.GFX0.CPUZ"), Group::Cpu);
    }

    #[test]
    fn built_temperatures_carry_their_group() {
        let list = build_temperatures([
            pair("\\_SB.TZ01", 3278.0),
            pair("\\_TZ.CPUZ", 3300.0),
            pair("\\_SB.PCI0.GFX0.TZ02", 3350.0),
        ]);
        let group_of = |label: &str| list.iter().find(|t| t.label == label).unwrap().group;
        assert_eq!(group_of("TZ01"), Group::System);
        assert_eq!(group_of("CPUZ"), Group::Cpu);
        assert_eq!(group_of("TZ02"), Group::Gpu);
    }
}
