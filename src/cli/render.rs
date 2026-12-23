//! Text and JSON renderings of a snapshot for the terminal. Pure functions: no
//! I/O.

use hardware_info::model::{Snapshot, SystemInfo};
use hardware_info::number_format::NumberFormat;
use hardware_info::report::{
    battery_rows, detail_sections, fan_explanation, format_rpm, group_explanation, system_rows,
    visible_groups,
};

/// Formats a Celsius reading, or `n/a` when there is no valid reading.
fn format_celsius(celsius: Option<f64>, numbers: &NumberFormat) -> String {
    match celsius {
        Some(value) => format!("{} \u{b0}C", numbers.fixed(value, 1)),
        None => "n/a".to_string(),
    }
}

/// Multi-line human-readable report.
pub fn render_text(
    info: &SystemInfo,
    snapshot: &Snapshot,
    version: &str,
    numbers: &NumberFormat,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("Hardware Info {version}\n"));
    for row in system_rows(info, numbers) {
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
                    format_celsius(temperature.celsius, numbers),
                ));
            }
        }
    }
    if let Some(hottest) = snapshot.hottest() {
        out.push_str(&format!(
            "  Hottest: {} ({})\n",
            format_celsius(hottest.celsius, numbers),
            hottest.label
        ));
    }
    if let Some(message) = group_explanation(snapshot) {
        out.push_str(&format!("  {message}\n"));
    }

    out.push_str("\nFans\n");
    for fan in &snapshot.fans {
        out.push_str(&format!(
            "  {}  {}\n",
            fan.label,
            format_rpm(fan.rpm, numbers)
        ));
    }
    if let Some(message) = fan_explanation(snapshot) {
        out.push_str(&format!("  {message}\n"));
    }

    out.push_str("\nPower & Battery\n");
    for row in battery_rows(snapshot, numbers) {
        let label = if row.label.is_empty() {
            String::new()
        } else {
            format!("{}:", row.label)
        };
        out.push_str(&format!("  {:<22}{}\n", label, row.value));
    }

    for section in detail_sections(info, snapshot, numbers) {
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

fn json_i32(value: Option<i32>) -> String {
    value.map_or_else(|| "null".to_string(), |v| v.to_string())
}

fn json_static(value: Option<&'static str>) -> String {
    value.map_or_else(|| "null".to_string(), json_string)
}

fn json_adapter_inventory(inventory: &hardware_info::model::AdapterInventory) -> String {
    let adapters = inventory
        .adapters
        .iter()
        .map(|adapter| {
            format!(
                "{{\"kind\":{},\"name\":{},\"description\":{},\"manufacturer\":{},\"bus\":{}}}",
                json_string(adapter.kind.key()),
                json_string(&adapter.name),
                json_option(&adapter.description),
                json_option(&adapter.manufacturer),
                json_option(&adapter.bus),
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"availability\":{},\"adapters\":[{}]}}",
        json_string(inventory.availability.key()),
        adapters
    )
}

fn json_optical_drive_inventory(inventory: &hardware_info::model::OpticalDriveInventory) -> String {
    let drives: Vec<String> = inventory
        .drives
        .iter()
        .map(|drive| {
            format!(
                "{{\"kind\":{},\"name\":{},\"description\":{},\"manufacturer\":{},\"bus\":{}}}",
                json_string(drive.kind.key()),
                json_string(&drive.name),
                json_option(&drive.description),
                json_option(&drive.manufacturer),
                json_option(&drive.bus),
            )
        })
        .collect();
    format!(
        "{{\"availability\":{},\"drives\":[{}]}}",
        json_string(inventory.availability.key()),
        drives.join(",")
    )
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

fn json_accelerators(values: &[hardware_info::model::AcceleratorInfo]) -> String {
    let items: Vec<String> = values
        .iter()
        .map(|value| {
            format!(
                "{{\"name\":{},\"description\":{},\"manufacturer\":{},\"driverProvider\":{},\"driverVersion\":{}}}",
                json_string(&value.name),
                json_option(&value.description),
                json_option(&value.manufacturer),
                json_option(&value.driver_provider),
                json_option(&value.driver_version),
            )
        })
        .collect();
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
    let warnings: Vec<String> = snapshot
        .warnings
        .iter()
        .map(String::as_str)
        .chain(snapshot.fan_note)
        .map(json_string)
        .collect();
    let batteries: Vec<String> = snapshot
        .batteries
        .iter()
        .map(|battery| {
            format!(
                "{{\"label\":{},\"chargePercent\":{},\"remainingMwh\":{},\"designMwh\":{},\"fullMwh\":{},\"cycleCount\":{},\"retentionPercent\":{},\"powerState\":{},\"rateMw\":{},\"temperatureTenthKelvin\":{},\"estimatedMinutes\":{}}}",
                json_string(&battery.label),
                json_u32(battery.charge_percent),
                json_u32(battery.remaining_mwh),
                json_u32(battery.design_mwh),
                json_u32(battery.full_mwh),
                json_u32(battery.cycle_count),
                json_u32(battery.retention_percent),
                json_string(battery.power_state.name()),
                json_i32(battery.rate_mw),
                json_u32(battery.temperature_tenth_kelvin),
                json_u32(battery.estimated_minutes),
            )
        })
        .collect();

    format!(
        "{{\"version\":{},\"device\":{{\"manufacturer\":{},\"model\":{},\"family\":{},\"placeholder\":{}}},\"cpu\":{{\"name\":{},\"logicalProcessors\":{},\"buildArchitecture\":{},\"nativeArchitecture\":{}}},\"gpus\":{},\"npus\":{},\"gpuDetails\":{},\"npuDetails\":{},\"networkHardware\":{{\"network\":{},\"bluetooth\":{}}},\"opticalDrives\":{},\"processor\":{},\"memory\":{},\"mainboard\":{},\"temperatures\":[{}],\"fans\":[{}],\"batteries\":[{}],\"batteryAvailability\":{},\"powerSource\":{},\"chargerWatts\":{},\"warnings\":[{}]}}",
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
        json_accelerators(&info.gpu_details),
        json_accelerators(&info.npu_details),
        json_adapter_inventory(&info.network_hardware.network),
        json_adapter_inventory(&info.network_hardware.bluetooth),
        json_optical_drive_inventory(&info.optical_drives),
        json_processor(info, snapshot),
        json_memory(info, snapshot),
        json_mainboard(info),
        temperatures.join(","),
        fans.join(","),
        batteries.join(","),
        json_string(snapshot.battery_availability.key()),
        json_static(
            snapshot
                .power_source
                .map(hardware_info::model::PowerSource::key)
        ),
        json_u32(snapshot.charger_watts),
        warnings.join(","),
    )
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
