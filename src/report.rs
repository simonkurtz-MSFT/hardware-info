//! Text and JSON renderings of a snapshot. Pure functions: no I/O.

use crate::model::{Snapshot, SystemInfo};

/// Formats a temperature for display, or `n/a` when there is no valid reading.
pub fn format_celsius(celsius: Option<f64>) -> String {
    match celsius {
        Some(value) => format!("{value:.1} \u{b0}C"),
        None => "n/a".to_string(),
    }
}

/// Formats a fan speed for display.
pub fn format_rpm(rpm: Option<u32>) -> String {
    match rpm {
        Some(value) => format!("{value} RPM"),
        None => "n/a".to_string(),
    }
}

/// Describes the machine's architecture, flagging emulation.
pub fn architecture_text(info: &SystemInfo) -> String {
    if info.build_arch == info.native_arch {
        format!("{} (native)", info.native_arch.name())
    } else {
        format!(
            "{} build running on {} (emulated)",
            info.build_arch.name(),
            info.native_arch.name()
        )
    }
}

/// Explains why no fan speed is shown, or `None` when at least one is.
pub fn fan_explanation(snapshot: &Snapshot) -> Option<&'static str> {
    if snapshot.has_fan_speed() {
        None
    } else if snapshot.fans.is_empty() {
        Some("No fan speed is exposed by this system. Windows has no standard fan interface.")
    } else {
        Some("A fan device exists, but its firmware does not report a speed.")
    }
}

/// Multi-line human-readable report.
pub fn render_text(info: &SystemInfo, snapshot: &Snapshot, version: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("Hardware Info {version}\n"));
    out.push_str(&format!("CPU:           {}\n", info.cpu_name));
    out.push_str(&format!(
        "Processors:    {} logical\n",
        info.logical_processors
    ));
    out.push_str(&format!("Architecture:  {}\n", architecture_text(info)));

    out.push_str("\nTemperatures\n");
    if snapshot.temperatures.is_empty() {
        out.push_str("  No temperature sensors were found.\n");
    }
    let width = snapshot
        .temperatures
        .iter()
        .map(|t| t.label.chars().count())
        .max()
        .unwrap_or(0);
    for temperature in &snapshot.temperatures {
        out.push_str(&format!(
            "  {:<width$}  {:>9}\n",
            temperature.label,
            format_celsius(temperature.celsius),
        ));
    }
    if let Some(hottest) = snapshot.hottest() {
        out.push_str(&format!(
            "  Hottest: {} ({})\n",
            format_celsius(hottest.celsius),
            hottest.label
        ));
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
pub fn json_string(text: &str) -> String {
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

/// Machine-readable report on a single line.
pub fn render_json(info: &SystemInfo, snapshot: &Snapshot, version: &str) -> String {
    let temperatures: Vec<String> = snapshot
        .temperatures
        .iter()
        .map(|t| {
            format!(
                "{{\"id\":{},\"label\":{},\"celsius\":{}}}",
                json_string(&t.id),
                json_string(&t.label),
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
        "{{\"version\":{},\"cpu\":{{\"name\":{},\"logicalProcessors\":{},\"buildArchitecture\":{},\"nativeArchitecture\":{}}},\"temperatures\":[{}],\"fans\":[{}],\"warnings\":[{}]}}",
        json_string(version),
        json_string(&info.cpu_name),
        info.logical_processors,
        json_string(info.build_arch.name()),
        json_string(info.native_arch.name()),
        temperatures.join(","),
        fans.join(","),
        warnings.join(","),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Arch, Fan, Temperature};

    fn info() -> SystemInfo {
        SystemInfo {
            cpu_name: "Test CPU".into(),
            logical_processors: 8,
            build_arch: Arch::X64,
            native_arch: Arch::X64,
        }
    }

    fn temp(id: &str, label: &str, celsius: Option<f64>) -> Temperature {
        Temperature {
            id: id.into(),
            label: label.into(),
            celsius,
        }
    }

    #[test]
    fn formats_values_and_missing_readings() {
        assert_eq!(format_celsius(Some(54.7)), "54.7 \u{b0}C");
        assert_eq!(format_celsius(None), "n/a");
        assert_eq!(format_rpm(Some(3200)), "3200 RPM");
        assert_eq!(format_rpm(None), "n/a");
    }

    #[test]
    fn flags_emulation_in_the_architecture_text() {
        let mut machine = info();
        assert_eq!(architecture_text(&machine), "x64 (native)");
        machine.native_arch = Arch::Arm64;
        assert_eq!(
            architecture_text(&machine),
            "x64 build running on ARM64 (emulated)"
        );
    }

    #[test]
    fn explains_missing_fan_speed_only_when_none_is_reported() {
        let mut snapshot = Snapshot::default();
        assert!(fan_explanation(&snapshot).unwrap().contains("No fan speed"));

        snapshot.fans.push(Fan {
            label: "ACPI fan 1".into(),
            rpm: None,
        });
        assert!(
            fan_explanation(&snapshot)
                .unwrap()
                .contains("does not report")
        );

        snapshot.fans[0].rpm = Some(2400);
        assert_eq!(fan_explanation(&snapshot), None);
    }

    #[test]
    fn text_report_lists_sensors_and_the_hottest_zone() {
        let snapshot = Snapshot {
            temperatures: vec![
                temp("a", "TPOL", None),
                temp("b", "TZ01", Some(41.0)),
                temp("c", "TZ02", Some(57.2)),
            ],
            ..Snapshot::default()
        };
        let text = render_text(&info(), &snapshot, "9.9.9");
        assert!(text.contains("Hardware Info 9.9.9"));
        assert!(text.contains("Test CPU"));
        assert!(text.contains("TZ01"));
        assert!(text.contains("n/a"));
        assert!(text.contains("Hottest: 57.2 \u{b0}C (TZ02)"));
        assert!(text.contains("No fan speed is exposed"));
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
        assert!(json.contains("\"celsius\":null"));
        assert!(json.contains("\"rpm\":null"));
        assert!(json.contains("\"warnings\":[\"w\"]"));
        assert!(json.starts_with('{') && json.ends_with('}'));
    }
}
