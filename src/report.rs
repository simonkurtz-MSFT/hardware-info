//! Text and JSON renderings of a snapshot. Pure functions: no I/O.

use crate::model::{Group, ProcessUsage, Snapshot, SystemInfo};
use crate::settings::TemperatureUnit;
use crate::usage::{format_cpu, format_memory};

/// Formats a temperature for display, or `n/a` when there is no valid reading.
pub fn format_celsius(celsius: Option<f64>) -> String {
    format_temperature(celsius, TemperatureUnit::Celsius)
}

/// Formats a Celsius reading in the chosen unit, or `n/a` when there is none.
pub fn format_temperature(celsius: Option<f64>, unit: TemperatureUnit) -> String {
    match celsius {
        Some(value) => format!("{:.1} {}", unit.from_celsius(value), unit.symbol()),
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

/// Shown when the firmware reports no make or model.
pub const DEVICE_NOT_REPORTED: &str = "not reported by firmware";
/// Shown when Windows lists no such component.
pub const NOT_DETECTED: &str = "not detected";
/// Shown under a device name that looks like an unfilled factory template.
pub const PLACEHOLDER_NOTE: &str = "Placeholder from firmware, not a real model.";

/// One labelled line of the system description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Empty for a continuation of the row above, such as a second GPU.
    pub label: &'static str,
    pub value: String,
    /// True when `value` says that nothing was found, so it can be dimmed.
    pub missing: bool,
}

impl Row {
    fn found(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            missing: false,
        }
    }

    fn missing(label: &'static str, value: &str) -> Self {
        Self {
            label,
            value: value.to_string(),
            missing: true,
        }
    }
}

/// Rows for a list of components, or one `not detected` row when it is empty.
fn component_rows(label: &'static str, names: &[String]) -> Vec<Row> {
    if names.is_empty() {
        return vec![Row::missing(label, NOT_DETECTED)];
    }
    names
        .iter()
        .enumerate()
        .map(|(i, name)| Row::found(if i == 0 { label } else { "" }, name.as_str()))
        .collect()
}

/// The lines that describe the machine, shared by the text report and the
/// window so they cannot disagree.
pub fn system_rows(info: &SystemInfo) -> Vec<Row> {
    let mut rows = Vec::new();
    match info.device.display_name() {
        Some(name) => {
            rows.push(Row::found("Device", name));
            if info.device.placeholder {
                rows.push(Row::missing("", PLACEHOLDER_NOTE));
            }
        }
        None => rows.push(Row::missing("Device", DEVICE_NOT_REPORTED)),
    }
    rows.push(Row::found("CPU", info.cpu_name.as_str()));
    rows.push(Row::found(
        "Processors",
        format!("{} logical", info.logical_processors),
    ));
    rows.extend(component_rows("GPU", &info.gpus));
    rows.extend(component_rows("NPU", &info.npus));
    rows.push(Row::found("Architecture", architecture_text(info)));
    rows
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

/// Rows describing this program's own resource use, or `n/a` rows when it
/// could not be read.
pub fn process_rows(usage: Option<&ProcessUsage>) -> Vec<Row> {
    match usage {
        Some(usage) => vec![
            Row::found("CPU", format_cpu(usage.cpu_tenths)),
            Row::found("Memory", format_memory(usage)),
        ],
        None => vec![Row::missing("CPU", "n/a"), Row::missing("Memory", "n/a")],
    }
}

/// The groups that have at least one sensor, in display order. Empty groups
/// are left out rather than shown as empty headings.
pub fn visible_groups(snapshot: &Snapshot) -> Vec<Group> {
    Group::ALL
        .into_iter()
        .filter(|&group| snapshot.in_group(group).next().is_some())
        .collect()
}

/// Explains how sensors were assigned to groups, or `None` when there are no
/// sensors or every group has some.
pub fn group_explanation(snapshot: &Snapshot) -> Option<&'static str> {
    let all_attributed = [Group::Cpu, Group::Gpu, Group::Npu]
        .into_iter()
        .all(|group| snapshot.in_group(group).next().is_some());
    if snapshot.temperatures.is_empty() || all_attributed {
        None
    } else {
        Some(
            "Windows does not say which component a zone measures. A zone is listed \
             under CPU, GPU or NPU only when its firmware name says so; the rest \
             are System.",
        )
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
    use crate::device::DeviceInfo;
    use crate::model::{Arch, Fan, Temperature};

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

    fn values(rows: &[Row], label: &str) -> Vec<String> {
        rows.iter()
            .filter(|row| row.label == label)
            .map(|row| row.value.clone())
            .collect()
    }

    fn temp(id: &str, label: &str, celsius: Option<f64>) -> Temperature {
        grouped(id, label, celsius, Group::System)
    }

    fn grouped(id: &str, label: &str, celsius: Option<f64>, group: Group) -> Temperature {
        Temperature {
            id: id.into(),
            label: label.into(),
            celsius,
            group,
        }
    }

    #[test]
    fn formats_values_and_missing_readings() {
        assert_eq!(format_celsius(Some(54.7)), "54.7 \u{b0}C");
        assert_eq!(format_celsius(None), "n/a");
        assert_eq!(
            format_temperature(Some(54.7), TemperatureUnit::Fahrenheit),
            "130.5 \u{b0}F"
        );
        assert_eq!(format_temperature(None, TemperatureUnit::Fahrenheit), "n/a");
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
    fn system_rows_name_every_component() {
        let rows = system_rows(&info());
        assert_eq!(values(&rows, "Device"), ["Contoso Laptop 7"]);
        assert_eq!(values(&rows, "CPU"), ["Test CPU"]);
        assert_eq!(values(&rows, "GPU"), ["Test GPU"]);
        assert_eq!(values(&rows, "NPU"), ["Test NPU"]);
        assert!(rows.iter().all(|row| !row.missing));
    }

    #[test]
    fn system_rows_say_so_when_a_component_is_absent() {
        let mut machine = info();
        machine.device = DeviceInfo::default();
        machine.gpus.clear();
        machine.npus.clear();
        let rows = system_rows(&machine);
        assert_eq!(values(&rows, "Device"), [DEVICE_NOT_REPORTED]);
        assert_eq!(values(&rows, "GPU"), [NOT_DETECTED]);
        assert_eq!(values(&rows, "NPU"), [NOT_DETECTED]);
        let missing = rows.iter().filter(|row| row.missing).count();
        assert_eq!(missing, 3);
    }

    #[test]
    fn system_rows_list_each_adapter_and_flag_a_placeholder_model() {
        let mut machine = info();
        machine.gpus = vec!["GPU A".into(), "GPU B".into()];
        machine.device = DeviceInfo::from_firmware(Some("OEM"), Some("System Product Name"), None);
        let rows = system_rows(&machine);
        let gpu_rows: Vec<_> = rows
            .iter()
            .filter(|r| r.value.starts_with("GPU "))
            .collect();
        assert_eq!(gpu_rows.len(), 2);
        assert_eq!(gpu_rows[0].label, "GPU");
        assert_eq!(gpu_rows[1].label, "");
        assert!(rows.iter().any(|row| row.value == PLACEHOLDER_NOTE));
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
        assert!(text.contains("Device:        Contoso Laptop 7"));
        assert!(text.contains("CPU:           Test CPU"));
        assert!(text.contains("GPU:           Test GPU"));
        assert!(text.contains("NPU:           Test NPU"));
        assert!(text.contains("TZ01"));
        assert!(text.contains("n/a"));
        assert!(text.contains("Hottest: 57.2 \u{b0}C (TZ02)"));
        assert!(text.contains("No fan speed is exposed"));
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
    fn only_groups_with_sensors_are_visible() {
        assert_eq!(visible_groups(&Snapshot::default()), []);
        assert_eq!(
            visible_groups(&grouped_snapshot()),
            [Group::System, Group::Cpu]
        );
        let gpu_only = Snapshot {
            temperatures: vec![grouped("\\_TZ.GFXZ", "GFXZ", None, Group::Gpu)],
            ..Snapshot::default()
        };
        assert_eq!(visible_groups(&gpu_only), [Group::Gpu]);
    }

    #[test]
    fn process_rows_show_cpu_and_memory_or_n_a() {
        let usage = ProcessUsage {
            cpu_tenths: Some(4),
            working_set_tenth_mb: 201,
            private_tenth_mb: 62,
        };
        let rows = process_rows(Some(&usage));
        assert_eq!(values(&rows, "CPU"), ["0.4%"]);
        assert_eq!(values(&rows, "Memory"), ["20.1 MB (6.2 MB private)"]);

        let first = ProcessUsage {
            cpu_tenths: None,
            ..usage
        };
        assert_eq!(values(&process_rows(Some(&first)), "CPU"), ["measuring"]);

        let unread = process_rows(None);
        assert_eq!(values(&unread, "CPU"), ["n/a"]);
        assert!(unread.iter().all(|row| row.missing));
    }

    #[test]
    fn group_explanation_is_only_given_when_it_applies() {
        assert_eq!(group_explanation(&Snapshot::default()), None, "no sensors");
        assert!(group_explanation(&grouped_snapshot()).is_some());

        let all = Snapshot {
            temperatures: vec![
                grouped("a", "A", Some(1.0), Group::Cpu),
                grouped("b", "B", Some(1.0), Group::Gpu),
                grouped("c", "C", Some(1.0), Group::Npu),
            ],
            ..Snapshot::default()
        };
        assert_eq!(group_explanation(&all), None);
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
            process: None,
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
