//! Text and JSON renderings of a snapshot for the terminal. Pure functions: no
//! I/O.

use hardware_info::model::{Snapshot, SystemInfo};
use hardware_info::report::{
    detail_sections, fan_explanation, format_rpm, group_explanation, system_rows, visible_groups,
};

/// Formats a Celsius reading, or `n/a` when there is no valid reading.
fn format_celsius(celsius: Option<f64>) -> String {
    match celsius {
        Some(value) => format!("{value:.1} \u{b0}C"),
        None => "n/a".to_string(),
    }
}

/// Multi-line human-readable report.
pub fn render_text(info: &SystemInfo, snapshot: &Snapshot, version: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("Hardware Info {version}\n"));
    for row in system_rows(info) {
        if row.label.is_empty() {
            out.push_str(&format!("{:<15}{}\n", "", row.value));
        } else {
            out.push_str(&format!("{:<15}{}\n", format!("{}:", row.label), row.value));
        }
    }

    out.push_str("\nTemperatures\n");
    if snapshot.temperatures.is_empty() {
        out.push_str("  No temperature sensors were found.\n");
    } else {
        let width = snapshot
            .temperatures
            .iter()
            .map(|t| t.label.chars().count())
            .max()
            .unwrap_or(0);
        for group in visible_groups(snapshot) {
            out.push_str(&format!("  {}\n", group.name()));
            for temperature in snapshot.in_group(group) {
                out.push_str(&format!(
                    "    {:<width$}  {:>9}\n",
                    temperature.label,
                    format_celsius(temperature.celsius),
                ));
            }
        }
    }
    if let Some(hottest) = snapshot.hottest() {
        out.push_str(&format!(
            "  Hottest: {} ({})\n",
            format_celsius(hottest.celsius),
            hottest.label
        ));
    }
    if let Some(message) = group_explanation(snapshot) {
        out.push_str(&format!("  {message}\n"));
    }

    out.push_str("\nFans\n");
    for fan in &snapshot.fans {
        out.push_str(&format!("  {}  {}\n", fan.label, format_rpm(fan.rpm)));
    }
    if let Some(message) = fan_explanation(snapshot) {
        out.push_str(&format!("  {message}\n"));
    }

    for section in detail_sections(info, snapshot) {
        out.push_str(&format!("\n{}\n", section.heading));
        let width = section
            .rows
            .iter()
            .map(|row| row.label.chars().count())
            .max()
            .unwrap_or(0)
            + 3;
        for row in &section.rows {
            let label = if row.label.is_empty() {
                String::new()
            } else {
                format!("{}:", row.label)
            };
            out.push_str(&format!("  {label:<width$}{}\n", row.value));
        }
    }

    for warning in &snapshot.warnings {
        out.push_str(&format!("\nWarning: {warning}\n"));
    }
    out
}

/// Escapes `text` as a JSON string literal, including the quotes.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_number(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v:.1}"),
        _ => "null".to_string(),
    }
}

fn json_option(value: &Option<String>) -> String {
    value
        .as_deref()
        .map_or_else(|| "null".to_string(), json_string)
}

fn json_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|v| json_string(v)).collect();
    format!("[{}]", items.join(","))
}

fn json_u32(value: Option<u32>) -> String {
    value.map_or_else(|| "null".to_string(), |v| v.to_string())
}

fn json_static(value: Option<&'static str>) -> String {
    value.map_or_else(|| "null".to_string(), json_string)
}

/// The processor object: identification, speeds, layout and instruction sets.
fn json_processor(info: &SystemInfo, snapshot: &Snapshot) -> String {
    let processor = &info.hardware.processor;
    let topology = &processor.topology;
    let classes: Vec<String> = topology
        .core_groups
        .iter()
        .map(|g| {
            format!(
                "{{\"efficiencyClass\":{},\"cores\":{},\"threads\":{}}}",
                g.efficiency_class, g.cores, g.threads
            )
        })
        .collect();
    let caches: Vec<String> = topology
        .caches
        .iter()
        .map(|c| {
            format!(
                "{{\"level\":{},\"type\":{},\"sizeBytes\":{},\"count\":{}}}",
                c.level,
                json_string(c.kind.name()),
                c.size_bytes,
                c.count
            )
        })
        .collect();
    let sets: Vec<String> = processor
        .instruction_sets
        .iter()
        .map(|s| json_string(s))
        .collect();
    format!(
        "{{\"vendor\":{},\"identification\":{},\"cores\":{},\"threads\":{},\"coreClasses\":[{}],\"baseMhz\":{},\"currentMhz\":{},\"maxMhz\":{},\"externalMhz\":{},\"caches\":[{}],\"instructionSets\":[{}]}}",
        json_option(&processor.vendor),
        json_option(&processor.identification),
        topology.cores(),
        topology.threads(),
        classes.join(","),
        json_u32(processor.base_mhz),
        json_u32(snapshot.cpu_mhz),
        json_u32(processor.max_mhz),
        json_u32(processor.external_mhz),
        caches.join(","),
        sets.join(","),
    )
}

/// The memory object: modules the firmware lists and the live usage.
fn json_memory(info: &SystemInfo, snapshot: &Snapshot) -> String {
    let modules: Vec<String> = info
        .hardware
        .memory
        .iter()
        .map(|m| {
            format!(
                "{{\"locator\":{},\"populated\":{},\"sizeMb\":{},\"type\":{},\"form\":{},\"ratedMts\":{},\"configuredMts\":{},\"manufacturer\":{},\"partNumber\":{}}}",
                json_option(&m.locator),
                m.populated,
                json_u32(m.size_mb),
                json_static(m.kind),
                json_static(m.form),
                json_u32(m.rated_mts),
                json_u32(m.configured_mts),
                json_option(&m.manufacturer),
                json_option(&m.part_number),
            )
        })
        .collect();
    format!(
        "{{\"usedMb\":{},\"totalMb\":{},\"modules\":[{}]}}",
        json_u32(snapshot.memory.map(|m| m.used_mb)),
        json_u32(snapshot.memory.map(|m| m.total_mb)),
        modules.join(","),
    )
}

fn json_mainboard(info: &SystemInfo) -> String {
    let board = &info.hardware.board;
    format!(
        "{{\"manufacturer\":{},\"model\":{},\"version\":{},\"biosVendor\":{},\"biosVersion\":{},\"biosDate\":{}}}",
        json_option(&board.manufacturer),
        json_option(&board.model),
        json_option(&board.version),
        json_option(&board.bios_vendor),
        json_option(&board.bios_version),
        json_option(&board.bios_date),
    )
}

/// Machine-readable report on a single line.
pub fn render_json(info: &SystemInfo, snapshot: &Snapshot, version: &str) -> String {
    let temperatures: Vec<String> = snapshot
        .temperatures
        .iter()
        .map(|t| {
            format!(
                "{{\"id\":{},\"label\":{},\"group\":{},\"celsius\":{}}}",
                json_string(&t.id),
                json_string(&t.label),
                json_string(t.group.key()),
                json_number(t.celsius)
            )
        })
        .collect();
    let fans: Vec<String> = snapshot
        .fans
        .iter()
        .map(|f| {
            let rpm = f.rpm.map_or_else(|| "null".to_string(), |v| v.to_string());
            format!("{{\"label\":{},\"rpm\":{}}}", json_string(&f.label), rpm)
        })
        .collect();
    let warnings: Vec<String> = snapshot
        .warnings
        .iter()
        .map(String::as_str)
        .chain(snapshot.fan_note)
        .map(json_string)
        .collect();

    format!(
        "{{\"version\":{},\"device\":{{\"manufacturer\":{},\"model\":{},\"family\":{},\"placeholder\":{}}},\"cpu\":{{\"name\":{},\"logicalProcessors\":{},\"buildArchitecture\":{},\"nativeArchitecture\":{}}},\"gpus\":{},\"npus\":{},\"processor\":{},\"memory\":{},\"mainboard\":{},\"temperatures\":[{}],\"fans\":[{}],\"warnings\":[{}]}}",
        json_string(version),
        json_option(&info.device.manufacturer),
        json_option(&info.device.model),
        json_option(&info.device.family),
        info.device.placeholder,
        json_string(&info.cpu_name),
        info.logical_processors,
        json_string(info.build_arch.name()),
        json_string(info.native_arch.name()),
        json_list(&info.gpus),
        json_list(&info.npus),
        json_processor(info, snapshot),
        json_memory(info, snapshot),
        json_mainboard(info),
        temperatures.join(","),
        fans.join(","),
        warnings.join(","),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_info::device::DeviceInfo;
    use hardware_info::hardware::{Board, Hardware, Processor};
    use hardware_info::model::{Arch, Fan, Group, MemoryUse, Temperature};
    use hardware_info::smbios::MemoryModule;
    use hardware_info::topology::{CacheGroup, CacheKind, CoreGroup, Topology};

    fn info() -> SystemInfo {
        SystemInfo {
            device: DeviceInfo::from_firmware(Some("Contoso"), Some("Laptop 7"), None),
            cpu_name: "Test CPU".into(),
            logical_processors: 8,
            gpus: vec!["Test GPU".into()],
            npus: vec!["Test NPU".into()],
            build_arch: Arch::X64,
            native_arch: Arch::X64,
            hardware: Hardware::default(),
        }
    }

    fn detailed_info() -> SystemInfo {
        let mut machine = info();
        machine.hardware = Hardware {
            processor: Processor {
                vendor: Some("GenuineContoso".into()),
                base_mhz: Some(1700),
                topology: Topology {
                    core_groups: vec![
                        CoreGroup {
                            efficiency_class: 1,
                            cores: 2,
                            threads: 4,
                        },
                        CoreGroup {
                            efficiency_class: 0,
                            cores: 4,
                            threads: 4,
                        },
                    ],
                    caches: vec![CacheGroup {
                        level: 3,
                        kind: CacheKind::Unified,
                        size_bytes: 12 << 20,
                        count: 1,
                    }],
                },
                instruction_sets: vec!["AVX", "AVX2"],
                ..Processor::default()
            },
            memory: vec![MemoryModule {
                locator: Some("DIMM \"A1\"".into()),
                populated: true,
                size_mb: Some(8192),
                kind: Some("DDR5"),
                form: None,
                rated_mts: Some(5600),
                configured_mts: None,
                manufacturer: None,
                part_number: None,
            }],
            board: Board {
                manufacturer: Some("Contoso".into()),
                ..Board::default()
            },
        };
        machine
    }

    fn grouped(id: &str, label: &str, celsius: Option<f64>, group: Group) -> Temperature {
        Temperature {
            id: id.into(),
            label: label.into(),
            celsius,
            group,
        }
    }

    fn temp(id: &str, label: &str, celsius: Option<f64>) -> Temperature {
        grouped(id, label, celsius, Group::System)
    }

    fn grouped_snapshot() -> Snapshot {
        Snapshot {
            temperatures: vec![
                grouped("\\_TZ.CPUZ", "CPUZ", Some(70.0), Group::Cpu),
                grouped("\\_SB.TZ01", "TZ01", Some(41.0), Group::System),
                grouped("\\_SB.TZ02", "TZ02", None, Group::System),
            ],
            ..Snapshot::default()
        }
    }

    #[test]
    fn formats_celsius_and_missing_readings() {
        assert_eq!(format_celsius(Some(54.7)), "54.7 \u{b0}C");
        assert_eq!(format_celsius(None), "n/a");
    }

    #[test]
    fn text_report_lists_sensors_and_the_hottest_zone() {
        let snapshot = Snapshot {
            temperatures: vec![
                temp("a", "THRM", None),
                temp("b", "TZ01", Some(41.0)),
                temp("c", "TZ02", Some(57.2)),
            ],
            ..Snapshot::default()
        };
        let text = render_text(&info(), &snapshot, "9.9.9");
        assert!(text.contains("Hardware Info 9.9.9"));
        assert!(text.contains("Device:        Contoso Laptop 7"));
        assert!(text.contains("CPU:           Test CPU"));
        assert!(text.contains("GPU:           Test GPU"));
        assert!(text.contains("NPU:           Test NPU"));
        assert!(text.contains("TZ01"));
        assert!(text.contains("n/a"));
        assert!(text.contains("Hottest: 57.2 \u{b0}C (TZ02)"));
        assert!(text.contains("No fan speed is available"));
    }

    #[test]
    fn text_report_groups_sensors_and_leaves_out_empty_groups() {
        let text = render_text(&info(), &grouped_snapshot(), "1.0.0");
        let order: Vec<usize> = ["  System\n", "TZ01", "  CPU\n", "CPUZ"]
            .iter()
            .map(|needle| text.find(needle).unwrap_or_else(|| panic!("{needle}")))
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
        assert!(!text.contains("  GPU\n"), "{text}");
        assert!(!text.contains("  NPU\n"), "{text}");
        assert!(!text.contains("no sensor identified"), "{text}");
        assert!(text.contains("Windows does not say which component"));
    }

    #[test]
    fn reports_fan_guidance_once_in_text_and_alongside_other_json_warnings() {
        let snapshot = Snapshot {
            fan_note: Some("Administrator may help."),
            warnings: vec!["Thermal zones unavailable.".into()],
            ..Snapshot::default()
        };
        let text = render_text(&info(), &snapshot, "1.0.0");
        assert!(text.contains("Fans\n  Administrator may help.\n"));
        assert_eq!(text.matches("Administrator may help.").count(), 1);
        let json = render_json(&info(), &snapshot, "1.0.0");
        assert!(
            json.contains(r#""warnings":["Thermal zones unavailable.","Administrator may help."]"#)
        );
    }

    #[test]
    fn json_escapes_special_characters() {
        assert_eq!(json_string("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
    }

    #[test]
    fn json_report_uses_null_for_missing_values() {
        let snapshot = Snapshot {
            temperatures: vec![temp("\\_SB.TZ01", "TZ01", None)],
            fans: vec![Fan {
                label: "ACPI fan 1".into(),
                rpm: None,
            }],
            warnings: vec!["w".into()],
            ..Snapshot::default()
        };
        let json = render_json(&info(), &snapshot, "1.0.0");
        assert!(json.contains("\"id\":\"\\\\_SB.TZ01\""));
        assert!(json.contains("\"group\":\"system\""));
        assert!(json.contains("\"celsius\":null"));
        assert!(json.contains("\"rpm\":null"));
        assert!(json.contains("\"warnings\":[\"w\"]"));
        assert!(json.starts_with('{') && json.ends_with('}'));
    }

    #[test]
    fn json_report_describes_the_device_and_accelerators() {
        let json = render_json(&info(), &Snapshot::default(), "1.0.0");
        assert!(json.contains(
            "\"device\":{\"manufacturer\":\"Contoso\",\"model\":\"Laptop 7\",\"family\":null,\"placeholder\":false}"
        ));
        assert!(json.contains("\"gpus\":[\"Test GPU\"]"));
        assert!(json.contains("\"npus\":[\"Test NPU\"]"));

        let mut bare = info();
        bare.device = DeviceInfo::default();
        bare.gpus.clear();
        bare.npus.clear();
        let json = render_json(&bare, &Snapshot::default(), "1.0.0");
        assert!(json.contains("\"manufacturer\":null,\"model\":null"));
        assert!(json.contains("\"gpus\":[],\"npus\":[]"));
    }

    #[test]
    fn text_report_lists_the_detail_sections_after_the_fans() {
        let snapshot = Snapshot {
            cpu_mhz: Some(2400),
            memory: MemoryUse::from_bytes(16 << 30, 8 << 30),
            ..Snapshot::default()
        };
        let text = render_text(&detailed_info(), &snapshot, "1.0.0");
        let order: Vec<usize> = [
            "\nFans\n",
            "\nProcessor\n",
            "\nMemory\n",
            "\nMainboard and BIOS\n",
        ]
        .iter()
        .map(|needle| {
            text.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {text}"))
        })
        .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
        assert!(
            text.contains("  Vendor:            GenuineContoso\n"),
            "{text}"
        );
        assert!(text.contains("(2 performance, 4 efficiency)"), "{text}");
        assert!(text.contains("Current clock:     2400 MHz"), "{text}");
        assert!(text.contains("L3 cache:          12 MB"), "{text}");
        assert!(
            text.contains("In use:     8.0 GB of 16.0 GB (50%)"),
            "{text}"
        );
    }

    #[test]
    fn text_report_omits_sections_it_has_nothing_for() {
        let text = render_text(&info(), &Snapshot::default(), "1.0.0");
        for heading in ["\nProcessor\n", "\nMemory\n", "\nMainboard and BIOS\n"] {
            assert!(!text.contains(heading), "{text}");
        }
    }

    #[test]
    fn json_report_describes_the_processor_memory_and_mainboard() {
        let snapshot = Snapshot {
            cpu_mhz: Some(2400),
            memory: MemoryUse::from_bytes(16 << 30, 8 << 30),
            ..Snapshot::default()
        };
        let json = render_json(&detailed_info(), &snapshot, "1.0.0");
        assert!(json.contains("\"processor\":{\"vendor\":\"GenuineContoso\",\"identification\":null,\"cores\":6,\"threads\":8,"));
        assert!(json.contains("\"coreClasses\":[{\"efficiencyClass\":1,\"cores\":2,\"threads\":4},{\"efficiencyClass\":0,\"cores\":4,\"threads\":4}]"));
        assert!(
            json.contains(
                "\"baseMhz\":1700,\"currentMhz\":2400,\"maxMhz\":null,\"externalMhz\":null"
            )
        );
        assert!(json.contains(
            "\"caches\":[{\"level\":3,\"type\":\"unified\",\"sizeBytes\":12582912,\"count\":1}]"
        ));
        assert!(json.contains("\"instructionSets\":[\"AVX\",\"AVX2\"]"));
        assert!(json.contains("\"memory\":{\"usedMb\":8200,\"totalMb\":16400,\"modules\":[{\"locator\":\"DIMM \\\"A1\\\"\",\"populated\":true,\"sizeMb\":8192,\"type\":\"DDR5\",\"form\":null,\"ratedMts\":5600,\"configuredMts\":null,\"manufacturer\":null,\"partNumber\":null}]}"));
        assert!(json.contains("\"mainboard\":{\"manufacturer\":\"Contoso\",\"model\":null,"));
    }

    #[test]
    fn json_report_uses_null_and_empty_lists_when_details_are_unknown() {
        let json = render_json(&info(), &Snapshot::default(), "1.0.0");
        assert!(json.contains("\"processor\":{\"vendor\":null,\"identification\":null,\"cores\":0,\"threads\":0,\"coreClasses\":[],"));
        assert!(json.contains("\"memory\":{\"usedMb\":null,\"totalMb\":null,\"modules\":[]}"));
        assert!(json.contains("\"mainboard\":{\"manufacturer\":null,"));
    }
}
