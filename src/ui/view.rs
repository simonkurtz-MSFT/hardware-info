//! Display decisions for the window, kept free of any drawing code.

use crate::display::Inventory as DisplayInventory;
use crate::dxcore::{self, HardwareType};
use crate::settings::TemperatureUnit;
use hardware_info::model::{Group, Snapshot, SystemInfo};
use hardware_info::number_format::NumberFormat;
use hardware_info::report::{
    BatteryField, BatteryReport, PLACEHOLDER_NOTE, Row, accelerator_monitor_rows, battery_report,
    bluetooth_rows, cpu_rows, gpu_rows, mainboard_rows, memory_rows, network_rows, npu_rows,
    optical_drive_rows, system_rows,
};
use hardware_info::storage::StorageSnapshot;

/// Whether an available value or an explicitly requested placeholder is visible.
pub(crate) fn reading_visible(available: bool, show_unavailable: bool) -> bool {
    available || show_unavailable
}

/// Filters only presentation; cached missing rows remain available for toggling.
pub(crate) fn visible_rows<'a>(
    rows: &'a [Row],
    show_unavailable: bool,
    retained: Option<&'a [bool]>,
) -> impl Iterator<Item = &'a Row> + Clone {
    rows.iter()
        .enumerate()
        .filter(move |(index, row)| {
            reading_visible(!row.missing, show_unavailable)
                || retained.is_some_and(|visible| visible.get(*index) == Some(&true))
        })
        .map(|(_, row)| row)
}

/// Identifies device headings without treating missing inventory rows as devices.
pub(crate) fn device_heading(card: Card, row: &Row) -> bool {
    if row.missing {
        return false;
    }
    match card {
        Card::Displays
        | Card::Network
        | Card::Bluetooth
        | Card::OpticalDrives
        | Card::Memory
        | Card::Graphics
        | Card::NeuralProcessing => row.label.is_empty(),
        Card::Power => row.label == "Battery",
        Card::Storage => row.label == "Drive",
        _ => false,
    }
}

/// Extra space in 96-DPI pixels before subsequent device headings.
pub(crate) fn row_top_gap(card: Card, index: usize, row: &Row) -> i32 {
    let first_heading = if card == Card::Displays { 1 } else { 0 };
    if index > first_heading && device_heading(card, row) {
        12
    } else {
        0
    }
}

/// Formatted dashboard content, refreshed when live readings or units change.
pub(crate) struct DashboardRows {
    pub(crate) numbers: NumberFormat,
    pub(crate) system: Vec<Row>,
    pub(crate) system_note: Option<&'static str>,
    pub(crate) network: Vec<Row>,
    pub(crate) bluetooth: Vec<Row>,
    pub(crate) displays: Vec<Row>,
    pub(crate) mainboard: Vec<Row>,
    pub(crate) cpu: Vec<Row>,
    pub(crate) memory: Vec<Row>,
    pub(crate) graphics: Vec<Row>,
    pub(crate) neural: Vec<Row>,
    pub(crate) power: Vec<Row>,
    pub(crate) power_visible: Vec<bool>,
    power_report: BatteryReport,
    power_history: PowerHistory,
    pub(crate) storage: Vec<Row>,
    pub(crate) optical_drives: Vec<Row>,
}

/// Visibility history contains only flags, never previous sensor values.
#[derive(Default)]
struct PowerHistory {
    charger: bool,
    batteries: Vec<Vec<BatteryField>>,
}

impl PowerHistory {
    fn visibility(&mut self, report: &BatteryReport, show_unavailable: bool) -> Vec<bool> {
        let mut visible = Vec::new();
        for row in &report.leading_rows {
            let shown = reading_visible(!row.missing, show_unavailable);
            let retained = if row.label == "Charger" {
                self.charger |= !row.missing;
                self.charger || shown
            } else {
                shown
            };
            visible.push(retained);
        }
        for (index, battery) in report.batteries.iter().enumerate() {
            visible.push(reading_visible(!battery.heading.missing, show_unavailable));
            if self.batteries.len() <= index {
                self.batteries.resize_with(index + 1, Vec::new);
            }
            for field in DASHBOARD_BATTERY_FIELDS {
                let row = battery.field(field);
                let shown = reading_visible(!row.missing, show_unavailable);
                if !row.missing && !self.batteries[index].contains(&field) {
                    self.batteries[index].push(field);
                }
                visible.push(self.batteries[index].contains(&field) || shown);
            }
        }
        visible
    }
}

const DASHBOARD_BATTERY_FIELDS: [BatteryField; 9] = [
    BatteryField::Charge,
    BatteryField::RemainingCapacity,
    BatteryField::FullChargeCapacity,
    BatteryField::DesignCapacity,
    BatteryField::CycleCount,
    BatteryField::CapacityRetention,
    BatteryField::PowerState,
    BatteryField::Rate,
    BatteryField::TimeEstimate,
];

fn dashboard_battery_label(field: BatteryField) -> &'static str {
    match field {
        BatteryField::Charge => "Charge",
        BatteryField::RemainingCapacity => "Remaining",
        BatteryField::DesignCapacity => "Design",
        BatteryField::FullChargeCapacity => "Full charge",
        BatteryField::CycleCount => "Cycles",
        BatteryField::CapacityRetention => "Retention",
        BatteryField::PowerState => "State",
        BatteryField::Rate => "Battery rate",
        BatteryField::TimeEstimate => "Time estimate",
    }
}

fn dashboard_battery_rows(report: &BatteryReport) -> Vec<Row> {
    let mut rows = report.leading_rows.clone();
    for battery in &report.batteries {
        rows.push(battery.heading.clone());
        for field in DASHBOARD_BATTERY_FIELDS {
            let mut row = battery.field(field).clone();
            row.label = dashboard_battery_label(field);
            rows.push(row);
        }
    }
    rows
}

impl DashboardRows {
    pub(crate) fn new(
        info: &SystemInfo,
        snapshot: &Snapshot,
        unit: TemperatureUnit,
        numbers: NumberFormat,
    ) -> Self {
        let mut system = system_rows(info, &numbers);
        let system_note = system
            .iter()
            .position(|row| row.missing && row.value == PLACEHOLDER_NOTE)
            .map(|index| {
                system.remove(index);
                PLACEHOLDER_NOTE
            });
        let storage = storage_rows(&StorageSnapshot::default(), unit, &numbers);
        let mut rows = Self {
            numbers,
            system,
            system_note,
            network: network_rows(info),
            bluetooth: bluetooth_rows(info),
            displays: Vec::new(),
            mainboard: mainboard_rows(info),
            cpu: Vec::new(),
            memory: Vec::new(),
            graphics: Vec::new(),
            neural: Vec::new(),
            power: Vec::new(),
            power_visible: Vec::new(),
            power_report: BatteryReport::default(),
            power_history: PowerHistory::default(),
            storage,
            optical_drives: optical_drive_rows(info),
        };
        rows.update_live(info, snapshot, unit);
        rows
    }

    pub(crate) fn update_power_visibility(&mut self, show_unavailable: bool) {
        self.power_visible = self
            .power_history
            .visibility(&self.power_report, show_unavailable);
    }

    pub(crate) fn update_live(
        &mut self,
        info: &SystemInfo,
        snapshot: &Snapshot,
        unit: TemperatureUnit,
    ) {
        self.update_live_with_dxcore(info, snapshot, unit, &dxcore::Snapshot::default());
    }

    pub(crate) fn update_live_with_dxcore(
        &mut self,
        info: &SystemInfo,
        snapshot: &Snapshot,
        unit: TemperatureUnit,
        dxcore: &dxcore::Snapshot,
    ) {
        self.power_report = battery_report(snapshot, &self.numbers);
        self.power = dashboard_battery_rows(&self.power_report);
        self.cpu = cpu_rows(info, snapshot, &self.numbers);
        self.memory = memory_rows(info, snapshot, &self.numbers);
        self.graphics = gpu_rows(info);
        if !info.gpus.is_empty() || !info.gpu_details.is_empty() {
            self.graphics.push(Row::found("", "Unattributed readings"));
            self.graphics.push(Row::found(
                "Attribution",
                "Firmware zones are not per-device",
            ));
            self.graphics
                .extend(accelerator_monitor_rows(snapshot, Group::Gpu, |value| {
                    format_temperature(value, unit, &self.numbers)
                }));
        }
        append_dxcore_readings(
            &mut self.graphics,
            info.gpus.len().max(info.gpu_details.len()) > 0,
            HardwareType::Gpu,
            dxcore,
            unit,
            &self.numbers,
        );
        self.neural = npu_rows(info);
        if !info.npus.is_empty() || !info.npu_details.is_empty() {
            self.neural.push(Row::found("", "Unattributed readings"));
            self.neural.push(Row::found(
                "Attribution",
                "Firmware zones are not per-device",
            ));
            self.neural
                .extend(accelerator_monitor_rows(snapshot, Group::Npu, |value| {
                    format_temperature(value, unit, &self.numbers)
                }));
        }
        append_dxcore_readings(
            &mut self.neural,
            info.npus.len().max(info.npu_details.len()) > 0,
            HardwareType::Npu,
            dxcore,
            unit,
            &self.numbers,
        );
    }

    pub(crate) fn update_displays(&mut self, inventory: &DisplayInventory) {
        self.displays = inventory.rows(&self.numbers);
    }

    pub(crate) fn update_storage(&mut self, snapshot: &StorageSnapshot, unit: TemperatureUnit) {
        self.storage = storage_rows(snapshot, unit, &self.numbers);
    }
}

fn append_dxcore_readings(
    rows: &mut Vec<Row>,
    setupapi_found_adapter: bool,
    hardware_type: HardwareType,
    dxcore: &dxcore::Snapshot,
    unit: TemperatureUnit,
    numbers: &NumberFormat,
) {
    let has_adapter = dxcore
        .adapters
        .iter()
        .any(|adapter| adapter.hardware_type == hardware_type);
    if has_adapter {
        rows.retain(|row| !row.missing || !["Clock", "Utilization", "Memory"].contains(&row.label));
        dxcore::append_adapter_rows(
            rows,
            hardware_type,
            &dxcore.adapters,
            |value| format_temperature(Some(value), unit, numbers),
            numbers,
        );
    } else if setupapi_found_adapter {
        rows.push(Row::missing("DXCore", "unavailable"));
    }
}

fn storage_temperature(
    celsius: Option<i16>,
    unit: TemperatureUnit,
    numbers: &NumberFormat,
) -> String {
    celsius
        .map(|value| format_temperature(Some(f64::from(value)), unit, numbers))
        .unwrap_or_else(|| "unavailable".to_string())
}

fn storage_rows(
    snapshot: &StorageSnapshot,
    unit: TemperatureUnit,
    numbers: &NumberFormat,
) -> Vec<Row> {
    use hardware_info::storage::StorageAvailability as Availability;

    if snapshot.availability == Availability::Pending {
        return vec![Row::missing("Storage", "Collecting storage readings...")];
    }
    if snapshot.devices.is_empty() {
        let value = match snapshot.availability {
            Availability::NoDevices => "No storage devices detected",
            Availability::Partial => "Some storage devices could not be enumerated",
            _ => "Storage information unavailable",
        };
        return vec![Row::missing("Storage", value)];
    }

    let mut rows = Vec::new();
    if snapshot.availability == Availability::Partial {
        rows.push(Row::missing(
            "Inventory",
            "Some storage devices could not be read",
        ));
    }
    for device in &snapshot.devices {
        rows.push(Row::found("Drive", device.label.as_str()));
        rows.push(match device.model.as_deref() {
            Some(model) => Row::found("Model", model),
            None => Row::missing("Model", "unavailable"),
        });
        rows.push(match device.bus {
            Some(bus) => Row::found("Connection", bus.label()),
            None => Row::missing("Connection", "unavailable"),
        });
        rows.push(match device.location {
            hardware_info::storage::StorageLocation::Internal => {
                Row::found("Drive type", "Internal")
            }
            hardware_info::storage::StorageLocation::External => {
                Row::found("Drive type", "External")
            }
            hardware_info::storage::StorageLocation::Unknown => {
                Row::missing("Drive type", "unknown")
            }
        });
        if !device.handle_opened {
            rows.push(Row::missing("Access", "Read-only access unavailable"));
        } else if !device.has_readings() {
            rows.push(Row::missing(
                "Readings",
                "Unavailable (unsupported or query failed)",
            ));
        }

        match device.capacity_bytes {
            Some(bytes) => rows.push(Row::found(
                "Capacity",
                format!(
                    "{} GiB",
                    numbers.fixed(bytes as f64 / (1024.0 * 1024.0 * 1024.0), 1)
                ),
            )),
            None => rows.push(Row::missing("Capacity", "unavailable")),
        }
        rows.push(Row {
            label: "Drive temperature",
            value: storage_temperature(device.device_temperature_celsius, unit, numbers),
            missing: device.device_temperature_celsius.is_none(),
        });
        rows.push(Row {
            label: "Controller temperature",
            value: storage_temperature(device.controller_temperature_celsius, unit, numbers),
            missing: device.controller_temperature_celsius.is_none(),
        });

        let Some(health) = device.nvme_health else {
            rows.push(Row::missing(
                "NVMe health",
                "Unavailable (unsupported or query failed)",
            ));
            continue;
        };
        let warning = if health.critical_warning == 0 {
            format!("0x{:02X} (no warning flags set)", health.critical_warning)
        } else {
            format!("0x{:02X} (warning flags set)", health.critical_warning)
        };
        rows.push(Row::found("Critical warnings", warning));
        rows.push(Row {
            label: "NVMe temperature",
            value: storage_temperature(health.temperature_celsius, unit, numbers),
            missing: health.temperature_celsius.is_none(),
        });
        rows.push(match health.available_spare_percent {
            Some(value) => Row::found("Available spare", format!("{}%", numbers.integer(value))),
            None => Row::missing("Available spare", "unavailable"),
        });
        rows.push(match health.available_spare_threshold_percent {
            Some(value) => Row::found("Spare threshold", format!("{}%", numbers.integer(value))),
            None => Row::missing("Spare threshold", "unavailable"),
        });
        rows.push(Row::found(
            "Endurance used",
            format!("{}% estimate", numbers.integer(health.percentage_used)),
        ));
        rows.push(match health.media_errors {
            Some(value) => Row::found("Media errors", numbers.integer(value)),
            None => Row::missing("Media errors", "unavailable"),
        });
        rows.push(match health.power_on_hours {
            Some(value) => Row::found("Power-on hours", numbers.integer(value)),
            None => Row::missing("Power-on hours", "unavailable"),
        });
    }
    rows
}

/// A rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    /// Whether the point lies inside, counting the left and top edges but not
    /// the right and bottom ones, as Windows does.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }
}

pub const MARGIN: i32 = 16;
pub const ROW_COLUMN_GAP: i32 = 12;

/// Returns the label's right edge and value's left edge around their divider.
pub fn row_column_edges(
    content_left: i32,
    label_width: i32,
    scale: impl Fn(i32) -> i32,
) -> (i32, i32) {
    let divider = content_left + label_width;
    let half_gap = scale(ROW_COLUMN_GAP / 2);
    (divider - half_gap, divider + half_gap)
}

/// A label/value row gets a colon only when it actually has a label.
pub fn labeled_row(label: &str) -> bool {
    !label.is_empty()
}

/// Leave room below the last card or warning when scrolling, but never
/// introduce a scrollbar just to reveal empty space.
pub fn scroll_limit(bottom: i32, viewport: i32, margin: i32) -> i32 {
    if bottom <= viewport {
        0
    } else {
        bottom - viewport + margin
    }
}

/// A shared label column that keeps the longest fixed label readable while
/// reserving space for values when the card is narrow.
pub fn shared_label_width(
    content_width: i32,
    minimum_label_width: i32,
    measured_label_width: i32,
    minimum_value_width: i32,
) -> i32 {
    let maximum_label_width = (content_width - minimum_value_width).max(1);
    minimum_label_width
        .max(measured_label_width)
        .min(maximum_label_width)
}

/// Card stacks share a scrollbar. On narrow screens both stacks use the same cursor.
pub struct Columns {
    pub width: i32,
    left: i32,
    gap: i32,
    next: [i32; 2],
    split: bool,
}

impl Columns {
    pub fn new(width: i32, top: i32, scale: impl Fn(i32) -> i32) -> Self {
        let left = scale(MARGIN);
        let gap = scale(12);
        let available = (width - 2 * left).max(1);
        let split = available >= 2 * scale(380) + gap;
        Self {
            width: if split {
                (available - gap) / 2
            } else {
                available
            },
            left,
            gap,
            next: [top; 2],
            split,
        }
    }

    #[cfg(test)]
    pub fn place(&mut self, card: Card, height: i32) -> Area {
        let right = match card {
            Card::System
            | Card::Network
            | Card::Bluetooth
            | Card::Displays
            | Card::Mainboard
            | Card::Power
            | Card::Storage
            | Card::OpticalDrives
            | Card::Temperatures
            | Card::Fans => false,
            Card::Processor | Card::Memory | Card::Graphics | Card::NeuralProcessing => true,
            Card::App => self.next[1] < self.next[0],
        };
        self.place_on(height, right)
    }

    pub fn place_in(&mut self, height: i32, column: LayoutColumn) -> Area {
        let right = match column {
            LayoutColumn::Left => false,
            LayoutColumn::Right => true,
            LayoutColumn::Balanced => self.next[1] < self.next[0],
        };
        self.place_on(height, right)
    }

    fn place_on(&mut self, height: i32, right: bool) -> Area {
        let index = usize::from(self.split && right);
        let left = self.left + index as i32 * (self.width + self.gap);
        let top = self.next[index];
        let bottom = top + height;
        self.next[index] = bottom + self.gap;
        Area {
            left,
            top,
            right: left + self.width,
            bottom,
        }
    }

    pub fn bottom(&self) -> i32 {
        self.next[0].max(self.next[1]) - self.gap
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutColumn {
    Left,
    Right,
    Balanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionId {
    System,
    Displays,
    Mainboard,
    Power,
    Fans,
    Temperatures,
    Storage,
    OpticalDrives,
    Processor,
    Graphics,
    NeuralProcessing,
    Memory,
    Network,
    Bluetooth,
    App,
}

impl SectionId {
    pub const ALL: [Self; 15] = [
        Self::System,
        Self::Displays,
        Self::Mainboard,
        Self::Power,
        Self::Fans,
        Self::Temperatures,
        Self::Storage,
        Self::OpticalDrives,
        Self::Processor,
        Self::Graphics,
        Self::NeuralProcessing,
        Self::Memory,
        Self::Network,
        Self::Bluetooth,
        Self::App,
    ];

    pub fn card(self) -> Card {
        match self {
            Self::System => Card::System,
            Self::Network => Card::Network,
            Self::Bluetooth => Card::Bluetooth,
            Self::Displays => Card::Displays,
            Self::Mainboard => Card::Mainboard,
            Self::Power => Card::Power,
            Self::Fans => Card::Fans,
            Self::Temperatures => Card::Temperatures,
            Self::Storage => Card::Storage,
            Self::OpticalDrives => Card::OpticalDrives,
            Self::Processor => Card::Processor,
            Self::Graphics => Card::Graphics,
            Self::NeuralProcessing => Card::NeuralProcessing,
            Self::Memory => Card::Memory,
            Self::App => Card::App,
        }
    }

    fn stable_name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Displays => "displays",
            Self::Mainboard => "mainboard",
            Self::Power => "power",
            Self::Fans => "fans",
            Self::Temperatures => "temperatures",
            Self::Storage => "storage",
            Self::OpticalDrives => "optical-drives",
            Self::Processor => "processor",
            Self::Graphics => "graphics",
            Self::NeuralProcessing => "neural-processing",
            Self::Memory => "memory",
            Self::Network => "network",
            Self::Bluetooth => "bluetooth",
            Self::App => "app",
        }
    }

    fn from_stable_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|section| section.stable_name() == name)
    }

    pub fn default_column(self) -> LayoutColumn {
        match self {
            Self::System
            | Self::Displays
            | Self::Mainboard
            | Self::Power
            | Self::Fans
            | Self::Temperatures
            | Self::Storage
            | Self::OpticalDrives => LayoutColumn::Left,
            Self::Processor
            | Self::Graphics
            | Self::NeuralProcessing
            | Self::Memory
            | Self::Network
            | Self::Bluetooth => LayoutColumn::Right,
            Self::App => LayoutColumn::Balanced,
        }
    }

    pub fn label(self) -> &'static str {
        self.card().title()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionPlacement {
    pub section: SectionId,
    pub column: LayoutColumn,
}

/// User-selected dashboard order, columns, and per-section collapsed state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionLayout {
    left: Vec<SectionId>,
    right: Vec<SectionId>,
    balanced: Option<SectionId>,
    collapsed: Vec<SectionId>,
}

impl Default for SectionLayout {
    fn default() -> Self {
        Self {
            left: vec![
                SectionId::System,
                SectionId::Displays,
                SectionId::Mainboard,
                SectionId::Power,
                SectionId::Fans,
                SectionId::Temperatures,
                SectionId::Storage,
                SectionId::OpticalDrives,
            ],
            right: vec![
                SectionId::Processor,
                SectionId::Graphics,
                SectionId::NeuralProcessing,
                SectionId::Memory,
                SectionId::Network,
                SectionId::Bluetooth,
            ],
            balanced: Some(SectionId::App),
            collapsed: Vec::new(),
        }
    }
}

impl SectionLayout {
    /// Parses a saved layout, accepting the legacy `v1` format as expanded.
    ///
    /// Missing or malformed data uses the default layout.
    pub fn parse(stored: Option<&str>) -> Self {
        let Some((version, entries)) = stored.and_then(|value| {
            value
                .strip_prefix("v1;")
                .map(|entries| (1, entries))
                .or_else(|| value.strip_prefix("v2;").map(|entries| (2, entries)))
        }) else {
            return Self::default();
        };
        let mut layout = Self {
            left: Vec::new(),
            right: Vec::new(),
            balanced: None,
            collapsed: Vec::new(),
        };
        let mut seen = Vec::new();
        for entry in entries.split(';').filter(|entry| !entry.is_empty()) {
            let mut parts = entry.split(':');
            let (Some(name), Some(column)) = (parts.next(), parts.next()) else {
                return Self::default();
            };
            let Some(section) = SectionId::from_stable_name(name) else {
                continue;
            };
            if seen.contains(&section) {
                continue;
            }
            let Some(column) = (match column {
                "L" => Some(LayoutColumn::Left),
                "R" => Some(LayoutColumn::Right),
                "B" => Some(LayoutColumn::Balanced),
                _ => None,
            }) else {
                return Self::default();
            };
            let is_collapsed = match (version, parts.next()) {
                (1, None) | (2, Some("E")) => false,
                (2, Some("C")) => true,
                _ => return Self::default(),
            };
            if parts.next().is_some() {
                return Self::default();
            }
            if column == LayoutColumn::Balanced && section != SectionId::App {
                continue;
            }
            seen.push(section);
            layout.insert(section, column, usize::MAX);
            if is_collapsed {
                layout.collapsed.push(section);
            }
        }

        if seen.is_empty() {
            return Self::default();
        }
        for section in SectionId::ALL {
            if !seen.contains(&section) {
                layout.insert(section, section.default_column(), usize::MAX);
            }
        }
        layout
    }

    /// Encodes the complete layout in the current versioned format.
    pub fn encode(&self) -> String {
        let mut entries = Vec::with_capacity(SectionId::ALL.len());
        for (sections, column) in [
            (&self.left, LayoutColumn::Left),
            (&self.right, LayoutColumn::Right),
        ] {
            entries.extend(sections.iter().map(|section| {
                format!(
                    "{}:{}:{}",
                    section.stable_name(),
                    column.code(),
                    if self.is_collapsed(*section) {
                        "C"
                    } else {
                        "E"
                    }
                )
            }));
        }
        if let Some(section) = self.balanced {
            entries.push(format!(
                "{}:B:{}",
                section.stable_name(),
                if self.is_collapsed(section) { "C" } else { "E" }
            ));
        }
        format!("v2;{}", entries.join(";"))
    }

    /// Returns whether `section` is currently collapsed.
    pub fn is_collapsed(&self, section: SectionId) -> bool {
        self.collapsed.contains(&section)
    }

    /// Toggles the collapsed state of `section`.
    pub fn toggle_collapsed(&mut self, section: SectionId) {
        if self.is_collapsed(section) {
            self.collapsed.retain(|candidate| *candidate != section);
        } else {
            self.collapsed.push(section);
        }
    }

    pub fn placements(&self) -> impl Iterator<Item = SectionPlacement> + '_ {
        self.left
            .iter()
            .map(|section| SectionPlacement {
                section: *section,
                column: LayoutColumn::Left,
            })
            .chain(self.right.iter().map(|section| SectionPlacement {
                section: *section,
                column: LayoutColumn::Right,
            }))
            .chain(self.balanced.iter().map(|section| SectionPlacement {
                section: *section,
                column: LayoutColumn::Balanced,
            }))
    }

    pub fn column(&self, section: SectionId) -> Option<LayoutColumn> {
        if self.left.contains(&section) {
            Some(LayoutColumn::Left)
        } else if self.right.contains(&section) {
            Some(LayoutColumn::Right)
        } else {
            self.balanced
                .filter(|balanced| *balanced == section)
                .map(|_| LayoutColumn::Balanced)
        }
    }

    pub fn position(&self, section: SectionId) -> Option<usize> {
        self.left
            .iter()
            .position(|candidate| *candidate == section)
            .or_else(|| {
                self.right
                    .iter()
                    .position(|candidate| *candidate == section)
            })
            .or_else(|| {
                self.balanced
                    .filter(|candidate| *candidate == section)
                    .map(|_| 0)
            })
    }

    pub fn move_before(&mut self, section: SectionId, target: SectionId, after: bool) -> bool {
        if section == target {
            return false;
        }
        let Some(target_column) = self.column(target) else {
            return false;
        };
        let (column, mut target_index) = match target_column {
            LayoutColumn::Left => {
                let Some(position) = self.position(target) else {
                    return false;
                };
                (target_column, position)
            }
            LayoutColumn::Right => {
                let Some(position) = self.position(target) else {
                    return false;
                };
                (target_column, position)
            }
            LayoutColumn::Balanced => (LayoutColumn::Right, self.right.len()),
        };
        if target_column != LayoutColumn::Balanced {
            target_index += usize::from(after);
        }
        if self.column(section) == Some(column)
            && self
                .position(section)
                .is_some_and(|position| position < target_index)
        {
            target_index -= 1;
        }
        self.move_to(section, column, target_index)
    }

    pub fn move_to(&mut self, section: SectionId, column: LayoutColumn, index: usize) -> bool {
        if column == LayoutColumn::Balanced && section != SectionId::App {
            return false;
        }
        let old = self.clone();
        self.remove(section);
        self.insert(section, column, index);
        *self != old
    }

    fn insert(&mut self, section: SectionId, column: LayoutColumn, index: usize) {
        match column {
            LayoutColumn::Left => self.left.insert(index.min(self.left.len()), section),
            LayoutColumn::Right => self.right.insert(index.min(self.right.len()), section),
            LayoutColumn::Balanced => self.balanced = Some(section),
        }
    }

    fn remove(&mut self, section: SectionId) {
        self.left.retain(|candidate| *candidate != section);
        self.right.retain(|candidate| *candidate != section);
        if self.balanced == Some(section) {
            self.balanced = None;
        }
    }

    pub fn move_one_step(&mut self, section: SectionId, down: bool) -> bool {
        let Some(column) = self.column(section) else {
            return false;
        };
        let (target_column, position, length) = match column {
            LayoutColumn::Left => {
                let Some(position) = self.left.iter().position(|candidate| *candidate == section)
                else {
                    return false;
                };
                (column, position, self.left.len())
            }
            LayoutColumn::Right => {
                let Some(position) = self
                    .right
                    .iter()
                    .position(|candidate| *candidate == section)
                else {
                    return false;
                };
                (column, position, self.right.len())
            }
            LayoutColumn::Balanced => (LayoutColumn::Right, 0, self.right.len()),
        };
        let target = if column == LayoutColumn::Balanced {
            0
        } else if down {
            position.saturating_add(1).min(length.saturating_sub(1))
        } else {
            position.saturating_sub(1)
        };
        if column != LayoutColumn::Balanced && target == position {
            return false;
        }
        self.move_to(section, target_column, target)
    }

    pub fn move_to_other_column(&mut self, section: SectionId, right: bool) -> bool {
        let target = if right {
            LayoutColumn::Right
        } else {
            LayoutColumn::Left
        };
        if self.column(section) == Some(target) {
            return false;
        }
        let target_index = match target {
            LayoutColumn::Left => self.left.len(),
            LayoutColumn::Right => self.right.len(),
            LayoutColumn::Balanced => unreachable!(),
        };
        self.move_to(section, target, target_index)
    }
}

impl LayoutColumn {
    fn code(self) -> &'static str {
        match self {
            Self::Left => "L",
            Self::Right => "R",
            Self::Balanced => "B",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left column",
            Self::Right => "right column",
            Self::Balanced => "balanced column",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionHit {
    pub section: SectionId,
    pub bounds: Area,
    pub handle: Area,
    pub toggle: Area,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropTarget {
    pub section: SectionId,
    pub after: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardReorder {
    pub original: SectionLayout,
    pub section: SectionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    System,
    Network,
    Bluetooth,
    Displays,
    Power,
    Storage,
    OpticalDrives,
    Temperatures,
    Fans,
    Processor,
    Memory,
    Mainboard,
    Graphics,
    NeuralProcessing,
    App,
}

impl Card {
    pub fn section(self) -> SectionId {
        match self {
            Self::System => SectionId::System,
            Self::Network => SectionId::Network,
            Self::Bluetooth => SectionId::Bluetooth,
            Self::Displays => SectionId::Displays,
            Self::Power => SectionId::Power,
            Self::Storage => SectionId::Storage,
            Self::OpticalDrives => SectionId::OpticalDrives,
            Self::Temperatures => SectionId::Temperatures,
            Self::Fans => SectionId::Fans,
            Self::Processor => SectionId::Processor,
            Self::Memory => SectionId::Memory,
            Self::Mainboard => SectionId::Mainboard,
            Self::Graphics => SectionId::Graphics,
            Self::NeuralProcessing => SectionId::NeuralProcessing,
            Self::App => SectionId::App,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Network => "Network",
            Self::Bluetooth => "Bluetooth",
            Self::Displays => "Displays",
            Self::Power => "Power & Battery",
            Self::Storage => "Storage",
            Self::OpticalDrives => "Optical Drives",
            Self::Temperatures => "Temperatures",
            Self::Fans => "Fans",
            Self::Processor => hardware_info::report::CPU_HEADING,
            Self::Memory => "Memory",
            Self::Mainboard => "Mainboard and BIOS",
            Self::Graphics => hardware_info::report::GPU_HEADING,
            Self::NeuralProcessing => hardware_info::report::NPU_HEADING,
            Self::App => "This app",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Hint {
    pub target: HintTarget,
    pub button: Area,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintTarget {
    Information(Card),
    Copy(SectionId),
}

#[derive(Default)]
pub struct Hints {
    pub buttons: Vec<Hint>,
    pub sections: Vec<SectionHit>,
    pub focused: Option<HintTarget>,
    pub open: Option<HintTarget>,
    pub popup: Option<Area>,
    // Keep the last hover after Escape so pointer jitter cannot reopen the note.
    hovered: Option<HintTarget>,
}

impl Hints {
    pub fn dismiss(&mut self) -> bool {
        let visible = self.open.is_some() || self.focused.is_some();
        self.open = None;
        self.popup = None;
        self.focused = None;
        visible
    }

    /// None means the pointer has left the dashboard, including for the menu bar.
    pub fn hover(&mut self, point: Option<(i32, i32)>) -> bool {
        let hit = if let Some((x, y)) = point {
            if self.popup.is_some_and(|rect| rect.contains(x, y)) {
                return false;
            }
            self.buttons
                .iter()
                .find(|h| h.button.contains(x, y))
                .map(|h| h.target)
        } else {
            None
        };
        if hit == self.hovered {
            return false;
        }
        self.hovered = hit;
        if hit.is_none() && self.focused.is_some() {
            return false;
        }
        let changed = self.dismiss();
        self.open = hit;
        changed || hit.is_some()
    }

    pub fn tab(&mut self, backwards: bool) -> Option<Area> {
        let count = self.buttons.len();
        if count == 0 {
            return None;
        }
        let current = self.focused.or(self.open);
        let index = self.buttons.iter().position(|h| Some(h.target) == current);
        let next = match (index, backwards) {
            (Some(i), true) => (i + count - 1) % count,
            (Some(i), false) => (i + 1) % count,
            (None, true) => count - 1,
            (None, false) => 0,
        };
        self.dismiss();
        self.focused = Some(self.buttons[next].target);
        Some(self.buttons[next].button)
    }
}

pub(crate) fn section_clipboard_text(
    title: &str,
    rows: &[Row],
    show_unavailable: bool,
    retained: Option<&[bool]>,
) -> String {
    let mut text = title.to_string();
    for row in visible_rows(rows, show_unavailable, retained) {
        text.push_str("\r\n");
        if row.value.is_empty() {
            text.push_str(row.label);
        } else if row.label.is_empty() {
            text.push_str(&row.value);
        } else {
            text.push_str(row.label);
            text.push_str(": ");
            text.push_str(&row.value);
        }
    }
    text
}

/// Prefer above the icon to keep the reading visible. Touch the button's
/// padded hit area so the pointer can move onto the note without closing it.
pub fn hint_area(button: Area, bounds: Area, width: i32, measure: impl Fn(i32) -> i32) -> Area {
    let mut width = width.min(bounds.right - bounds.left);
    let mut height = measure(width);
    let mut right = button.right.min(bounds.right).max(bounds.left + width);
    let above = button.top - height;
    let top = if above >= bounds.top {
        above
    } else if button.bottom + height <= bounds.bottom {
        button.bottom
    } else {
        right = button.left;
        width = width.min(right - bounds.left);
        height = measure(width);
        (button.top + button.bottom - height) / 2
    };
    let top = top.min(bounds.bottom - height).max(bounds.top);
    Area {
        left: right - width,
        top,
        right,
        bottom: top + height,
    }
}

/// Where the top-left corner of a `width` by `height` window goes so that it is
/// centered on `screen`, moved only as far as needed to stay inside `work` (the
/// screen minus the taskbar) so it never opens underneath it. A window larger
/// than `work` keeps its top-left corner visible.
pub fn centered_origin(screen: Area, work: Area, width: i32, height: i32) -> (i32, i32) {
    let x = screen.left + (screen.right - screen.left - width) / 2;
    let y = screen.top + (screen.bottom - screen.top - height) / 2;
    (
        x.min(work.right - width).max(work.left),
        y.min(work.bottom - height).max(work.top),
    )
}

/// Formats a Celsius reading in the chosen unit, or `n/a` when there is none.
pub fn format_temperature(
    celsius: Option<f64>,
    unit: TemperatureUnit,
    numbers: &NumberFormat,
) -> String {
    match celsius {
        Some(value) => format!(
            "{} {}",
            numbers.fixed(unit.convert_celsius(value), 1),
            unit.symbol()
        ),
        None => "n/a".to_string(),
    }
}

/// How hot a temperature is, for color coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Cool,
    Warm,
    Hot,
}

const WARM_FROM_C: f64 = 60.0;
const HOT_FROM_C: f64 = 80.0;
/// A full bar represents this temperature.
const BAR_FULL_C: f64 = 100.0;

pub fn heat(celsius: f64) -> Heat {
    if celsius >= HOT_FROM_C {
        Heat::Hot
    } else if celsius >= WARM_FROM_C {
        Heat::Warm
    } else {
        Heat::Cool
    }
}

/// Fraction of the bar to fill, from 0.0 to 1.0.
pub fn bar_fraction(celsius: f64) -> f64 {
    (celsius / BAR_FULL_C).clamp(0.0, 1.0)
}

#[cfg(test)]
#[path = "tests/view.rs"]
mod tests;
