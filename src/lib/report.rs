//! Presentation logic shared by the window and the terminal tool, so the two
//! cannot disagree about what a snapshot means. Pure functions: no I/O.

use crate::model::{Group, Snapshot, SystemInfo};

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

/// One labelled line of a description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Empty for a continuation of the row above, such as a second GPU.
    pub label: &'static str,
    pub value: String,
    /// True when `value` says that nothing was found, so it can be dimmed.
    pub missing: bool,
}

impl Row {
    pub fn found(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            missing: false,
        }
    }

    pub fn missing(label: &'static str, value: &str) -> Self {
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

    fn grouped(id: &str, label: &str, celsius: Option<f64>, group: Group) -> Temperature {
        Temperature {
            id: id.into(),
            label: label.into(),
            celsius,
            group,
        }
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
    fn formats_fan_speeds_and_missing_readings() {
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
}
