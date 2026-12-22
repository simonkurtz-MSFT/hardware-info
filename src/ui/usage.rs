//! Arithmetic and formatting for this program's own CPU and memory use. Pure
//! functions; the Windows readers live in `process.rs`.

use hardware_info::number_format::NumberFormat;
use hardware_info::report::Row;

const BYTES_PER_MB: f64 = 1024.0 * 1024.0;

/// How much CPU and memory this program itself is using, already rounded to
/// the precision shown so that an unchanged display compares equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Tenths of a percent of the whole machine's CPU capacity, or `None`
    /// until a second reading exists to measure against.
    pub cpu_tenths: Option<u32>,
    /// Whether Windows could not read this process's CPU time.
    pub cpu_unavailable: bool,
    /// Memory in RAM right now that only this program uses (its private working
    /// set, which Task Manager shows as Memory), in tenths of a megabyte.
    pub private_tenth_mb: u32,
    /// Everything of this program in RAM right now, private and shared (its
    /// working set), in tenths of a megabyte.
    pub total_tenth_mb: u32,
}

impl ProcessUsage {
    /// Memory in RAM that this program uses together with other programs, such
    /// as the Windows libraries every program loads. Derived from the rounded
    /// figures so that private plus shared always equals the total shown.
    pub fn shared_tenth_mb(&self) -> u32 {
        self.total_tenth_mb.saturating_sub(self.private_tenth_mb)
    }
}

/// Tenths of a percent of the whole machine's CPU capacity used by a process.
///
/// `cpu_100ns` is the process's CPU time (kernel plus user) spent since the
/// previous reading and `wall_100ns` the elapsed real time, both in 100 ns
/// units. `logical_processors` scales the result so that 100% means every
/// logical processor was fully busy, as in Task Manager. Returns `None` when no
/// time has elapsed.
pub fn cpu_tenths(cpu_100ns: u64, wall_100ns: u64, logical_processors: u32) -> Option<u32> {
    if wall_100ns == 0 {
        return None;
    }
    let capacity = wall_100ns as f64 * f64::from(logical_processors.max(1));
    let percent = (cpu_100ns as f64 / capacity * 100.0).clamp(0.0, 100.0);
    Some((percent * 10.0).round() as u32)
}

/// Bytes as tenths of a megabyte, rounded to nearest.
pub fn tenth_mb(bytes: u64) -> u32 {
    (bytes as f64 / BYTES_PER_MB * 10.0).round() as u32
}

/// Formats tenths of a unit with one decimal place.
fn one_decimal(tenths: u32, numbers: &NumberFormat) -> String {
    numbers.fixed(f64::from(tenths) / 10.0, 1)
}

/// `0.3%`, or `measuring` until a reading exists.
pub fn format_cpu(tenths: Option<u32>, numbers: &NumberFormat) -> String {
    match tenths {
        Some(value) => format!("{}%", one_decimal(value, numbers)),
        None => "measuring".to_string(),
    }
}

/// Formats a process CPU reading without confusing a failed OS query with its
/// initial baseline interval.
pub fn format_process_cpu(usage: &ProcessUsage, numbers: &NumberFormat) -> String {
    if usage.cpu_unavailable {
        "unavailable".to_string()
    } else {
        format_cpu(usage.cpu_tenths, numbers)
    }
}

/// `20.1 MB`.
pub fn format_megabytes(tenths: u32, numbers: &NumberFormat) -> String {
    format!("{} MB", one_decimal(tenths, numbers))
}

/// Label of the single row that shows private, shared and total memory.
pub const MEMORY_LABEL: &str = "Private / Shared / Total";

/// `5.4 MB / 15.2 MB / 20.6 MB`: private, shared and total, in that order.
pub fn format_memory(usage: &ProcessUsage, numbers: &NumberFormat) -> String {
    format!(
        "{} / {} / {}",
        format_megabytes(usage.private_tenth_mb, numbers),
        format_megabytes(usage.shared_tenth_mb(), numbers),
        format_megabytes(usage.total_tenth_mb, numbers)
    )
}

/// Separate the private field from the rest of the first line and any wrapped
/// text. Keep the slash with the neutral text, not the highlighted field.
pub fn memory_spans(text: &str, fits: impl Fn(&str) -> bool) -> (&str, &str, &str) {
    let delimiter = if text == MEMORY_LABEL {
        " / "
    } else {
        " MB / "
    };
    let offset = if text == MEMORY_LABEL { 0 } else { 3 };
    let Some(split) = text.find(delimiter).map(|index| index + offset) else {
        return ("", text, "");
    };
    if fits(text) {
        return (&text[..split], &text[split..], "");
    }
    // Move the whole total to the next line rather than stranding its unit.
    let mut end = text.rfind(delimiter).map_or(split, |index| index + offset);
    while end > split && !fits(&text[..end]) {
        end = text[..end].rfind(' ').unwrap_or(split);
    }
    (&text[..split], &text[split..end], text[end..].trim_start())
}

/// Working-set explanation for the This app information button.
pub const MEMORY_NOTE: &str = "Private is RAM used only by this app, like Task Manager's \
     Memory column. Shared is RAM that other apps can also use. Total is private plus shared.";

/// Rows describing this program itself: the rights it runs with, then its own
/// resource use (or `n/a` rows when that could not be read).
///
/// `elevated` is whether the process is running as Administrator, or `None`
/// when Windows would not say.
pub fn process_rows(
    usage: Option<&ProcessUsage>,
    elevated: Option<bool>,
    numbers: &NumberFormat,
) -> Vec<Row> {
    let privileges = match elevated {
        Some(true) => Row::found("Privileges", "Administrator"),
        Some(false) => Row::found("Privileges", "Standard user"),
        None => Row::missing("Privileges", "n/a"),
    };
    let mut rows = vec![privileges];
    rows.extend(match usage {
        Some(usage) => [
            Row::found("CPU", format_process_cpu(usage, numbers)),
            Row::found(MEMORY_LABEL, format_memory(usage, numbers)),
        ],
        None => [
            Row::missing("CPU", "n/a"),
            Row::missing(MEMORY_LABEL, "n/a"),
        ],
    });
    rows
}

#[cfg(test)]
#[path = "tests/usage.rs"]
mod tests;
