//! DXCore readings used only by the window. The native interface layer lives
//! in `window.rs`; this module keeps formatting and metric decisions safe and
//! testable without reading hardware in tests.

use hardware_info::number_format::NumberFormat;
use hardware_info::report::Row;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HardwareType {
    Gpu,
    Npu,
}

impl HardwareType {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Gpu => "GPU",
            Self::Npu => "NPU",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) adapters: Vec<Adapter>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Adapter {
    pub(crate) hardware_type: HardwareType,
    pub(crate) index: u32,
    pub(crate) driver_description: Option<String>,
    pub(crate) integrated: Option<bool>,
    pub(crate) dedicated_memory_bytes: Option<u64>,
    pub(crate) shared_memory_bytes: Option<u64>,
    pub(crate) physical: Vec<PhysicalAdapter>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PhysicalAdapter {
    pub(crate) index: u32,
    pub(crate) engine_count: Option<u32>,
    pub(crate) temperature_celsius: Option<f32>,
    pub(crate) dedicated_memory: Option<MemoryUsage>,
    pub(crate) shared_memory: Option<MemoryUsage>,
    pub(crate) memory_frequency_hertz: Option<u64>,
    pub(crate) engines: Vec<Engine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MemoryUsage {
    pub(crate) committed_bytes: u64,
    pub(crate) resident_bytes: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Engine {
    pub(crate) index: u32,
    pub(crate) utilization_percent: Option<f64>,
    pub(crate) frequency_hertz: Option<u64>,
}

pub(crate) fn utilization_percent(
    previous: Option<u64>,
    current: u64,
    elapsed_microseconds: u128,
) -> Option<f64> {
    let elapsed = u64::try_from(elapsed_microseconds).ok()?;
    let elapsed = elapsed.max(1);
    let delta = current.checked_sub(previous?)?;
    Some((delta.min(elapsed) as f64 / elapsed as f64 * 100.0).clamp(0.0, 100.0))
}

pub(crate) fn plausible_temperature(celsius: f32) -> Option<f32> {
    (celsius.is_finite() && (-40.0..=200.0).contains(&celsius)).then_some(celsius)
}

pub(crate) fn format_bytes(bytes: u64, numbers: &NumberFormat) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    format!("{} GiB", numbers.fixed(bytes as f64 / GIB, 1))
}

pub(crate) fn append_adapter_rows(
    rows: &mut Vec<Row>,
    hardware_type: HardwareType,
    adapters: &[Adapter],
    format_temperature: impl Fn(f64) -> String,
    numbers: &NumberFormat,
) {
    for adapter in adapters
        .iter()
        .filter(|adapter| adapter.hardware_type == hardware_type)
    {
        rows.push(Row::found(
            "",
            format!(
                "DXCore {} {} (separate inventory)",
                hardware_type.name(),
                adapter.index + 1
            ),
        ));
        if let Some(description) = &adapter.driver_description {
            rows.push(Row::found("Driver description", description));
        }
        if let Some(integrated) = adapter.integrated {
            rows.push(Row::found(
                "Integrated",
                if integrated { "yes" } else { "no" },
            ));
        }
        if let Some(bytes) = adapter.dedicated_memory_bytes {
            rows.push(Row::found(
                "Dedicated capacity",
                format_bytes(bytes, numbers),
            ));
        }
        if let Some(bytes) = adapter.shared_memory_bytes {
            rows.push(Row::found("Shared capacity", format_bytes(bytes, numbers)));
        }
        if adapter.physical.is_empty() {
            rows.push(Row::missing("DXCore telemetry", "unavailable"));
        }
        for physical in &adapter.physical {
            let prefix = if adapter.physical.len() > 1 {
                format!("Node {}: ", physical.index + 1)
            } else {
                String::new()
            };
            rows.push(match physical.engine_count {
                Some(count) => Row::found("Engine count", format!("{prefix}{count}")),
                None => missing_row("Engine count", format!("{prefix}unavailable")),
            });
            rows.push(match physical.temperature_celsius {
                Some(value) => Row::found(
                    "DXCore temperature",
                    format!("{prefix}{}", format_temperature(f64::from(value))),
                ),
                None => missing_row("DXCore temperature", format!("{prefix}unavailable")),
            });
            rows.push(memory_row(
                "Dedicated use",
                &prefix,
                physical.dedicated_memory,
                numbers,
            ));
            rows.push(memory_row(
                "Shared use",
                &prefix,
                physical.shared_memory,
                numbers,
            ));
            rows.push(match physical.memory_frequency_hertz {
                Some(value) => Row::found(
                    "Memory clock",
                    format!(
                        "{prefix}{} MHz",
                        numbers.fixed(value as f64 / 1_000_000.0, 0)
                    ),
                ),
                None => missing_row("Memory clock", format!("{prefix}unavailable")),
            });
            for engine in &physical.engines {
                let name = format!("Engine {}", engine.index + 1);
                rows.push(match engine.utilization_percent {
                    Some(value) => Row::found(
                        "Engine activity",
                        format!("{prefix}{name}: {}%", numbers.fixed(value, 1)),
                    ),
                    None => missing_row("Engine activity", format!("{prefix}{name}: unavailable")),
                });
                rows.push(match engine.frequency_hertz {
                    Some(value) => Row::found(
                        "Engine clock",
                        format!(
                            "{prefix}{name}: {} MHz",
                            numbers.fixed(value as f64 / 1_000_000.0, 0)
                        ),
                    ),
                    None => missing_row("Engine clock", format!("{prefix}{name}: unavailable")),
                });
            }
        }
    }
}

fn memory_row(
    label: &'static str,
    prefix: &str,
    usage: Option<MemoryUsage>,
    numbers: &NumberFormat,
) -> Row {
    match usage {
        Some(usage) => Row::found(
            label,
            format!(
                "{prefix}{} committed, {} resident",
                format_bytes(usage.committed_bytes, numbers),
                format_bytes(usage.resident_bytes, numbers)
            ),
        ),
        None => missing_row(label, format!("{prefix}unavailable")),
    }
}

fn missing_row(label: &'static str, value: impl Into<String>) -> Row {
    Row {
        label,
        value: value.into(),
        missing: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Positive tests
    #[test]
    fn engine_utilization_uses_counter_delta_and_bounds_percentages() {
        assert_eq!(utilization_percent(Some(100), 150, 100), Some(50.0));
        assert_eq!(utilization_percent(Some(100), 250, 100), Some(100.0));
    }

    #[test]
    fn adapter_rows_keep_gpu_and_npu_metrics_separate() {
        let adapters = [
            Adapter {
                hardware_type: HardwareType::Gpu,
                index: 0,
                driver_description: Some("Graphics driver".into()),
                integrated: Some(false),
                dedicated_memory_bytes: Some(8 * 1024 * 1024 * 1024),
                shared_memory_bytes: Some(2 * 1024 * 1024 * 1024),
                physical: vec![PhysicalAdapter {
                    index: 0,
                    engine_count: Some(1),
                    temperature_celsius: Some(55.0),
                    dedicated_memory: Some(MemoryUsage {
                        committed_bytes: 1024 * 1024 * 1024,
                        resident_bytes: 512 * 1024 * 1024,
                    }),
                    shared_memory: None,
                    memory_frequency_hertz: None,
                    engines: vec![Engine {
                        index: 0,
                        utilization_percent: Some(42.0),
                        frequency_hertz: Some(1_800_000_000),
                    }],
                }],
            },
            Adapter {
                hardware_type: HardwareType::Gpu,
                index: 1,
                driver_description: Some("Second graphics driver".into()),
                integrated: Some(true),
                dedicated_memory_bytes: None,
                shared_memory_bytes: None,
                physical: vec![PhysicalAdapter {
                    index: 0,
                    engine_count: Some(0),
                    temperature_celsius: None,
                    dedicated_memory: None,
                    shared_memory: None,
                    memory_frequency_hertz: None,
                    engines: Vec::new(),
                }],
            },
            Adapter {
                hardware_type: HardwareType::Npu,
                index: 0,
                driver_description: None,
                integrated: None,
                dedicated_memory_bytes: None,
                shared_memory_bytes: None,
                physical: vec![PhysicalAdapter {
                    index: 0,
                    engine_count: None,
                    temperature_celsius: None,
                    dedicated_memory: None,
                    shared_memory: None,
                    memory_frequency_hertz: None,
                    engines: Vec::new(),
                }],
            },
        ];
        let mut rows = Vec::new();
        append_adapter_rows(
            &mut rows,
            HardwareType::Gpu,
            &adapters,
            |value| format!("{value:.1} C"),
            &NumberFormat::invariant(),
        );
        assert!(
            rows.iter()
                .any(|row| row.value == "DXCore GPU 1 (separate inventory)" && row.label.is_empty())
        );
        assert!(
            rows.iter()
                .any(|row| row.value == "DXCore GPU 2 (separate inventory)" && row.label.is_empty())
        );
        assert!(rows.iter().any(|row| row.value == "Second graphics driver"));
        assert!(rows.iter().any(|row| row.value == "55.0 C"));
        assert!(
            rows.iter()
                .any(|row| row.label == "Engine count" && row.value == "1" && !row.missing)
        );
        assert!(
            rows.iter()
                .any(|row| row.label == "Shared use" && row.value == "unavailable" && row.missing)
        );
        assert!(rows.iter().any(|row| row.value == "Engine 1: 42.0%"));
        assert!(rows.iter().any(|row| row.value == "Engine 1: 1800 MHz"));
        assert!(!rows.iter().any(|row| row.value.contains("NPU")));
    }

    // Negative tests
    #[test]
    fn unsupported_and_reset_metrics_remain_unavailable() {
        assert_eq!(utilization_percent(None, 100, 100), None);
        assert_eq!(utilization_percent(Some(200), 100, 100), None);
        assert_eq!(utilization_percent(Some(100), 100, 0), Some(0.0));
        assert_eq!(plausible_temperature(f32::NAN), None);
        assert_eq!(plausible_temperature(250.0), None);
        assert_eq!(plausible_temperature(-50.0), None);
        assert_eq!(plausible_temperature(75.0), Some(75.0));
    }
}
