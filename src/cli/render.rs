//! Text and JSON renderings of a snapshot for the terminal. Pure functions: no
//! I/O.

use hardware_info::model::{Snapshot, SystemInfo};
use hardware_info::report::{
    fan_explanation, format_rpm, group_explanation, system_rows, visible_groups,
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
    let warnings: Vec<String> = snapshot.warnings.iter().map(|w| json_string(w)).collect();

    format!(
        "{{\"version\":{},\"device\":{{\"manufacturer\":{},\"model\":{},\"family\":{},\"placeholder\":{}}},\"cpu\":{{\"name\":{},\"logicalProcessors\":{},\"buildArchitecture\":{},\"nativeArchitecture\":{}}},\"gpus\":{},\"npus\":{},\"temperatures\":[{}],\"fans\":[{}],\"warnings\":[{}]}}",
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
        temperatures.join(","),
        fans.join(","),
        warnings.join(","),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_info::device::DeviceInfo;
    use hardware_info::model::{Arch, Fan, Group, Temperature};

    fn info() -> SystemInfo {
        SystemInfo {
            device: DeviceInfo::from_firmware(Some("Contoso"), Some("Laptop 7"), None),
            cpu_name: "Test CPU".into(),
            logical_processors: 8,
            gpus: vec!["Test GPU".into()],
            npus: vec!["Test NPU".into()],
            build_arch: Arch::X64,
            native_arch: Arch::X64,
        }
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
        assert!(text.contains("No fan speed is exposed"));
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
}
