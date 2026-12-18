//! Arithmetic and formatting for this program's own CPU and memory use. Pure
//! functions; the Windows readers live in `process.rs`.

use hardware_info::report::Row;

const BYTES_PER_MB: f64 = 1024.0 * 1024.0;

/// How much CPU and memory this program itself is using, already rounded to
/// the precision shown so that an unchanged display compares equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Tenths of a percent of the whole machine's CPU capacity, or `None`
    /// until a second reading exists to measure against.
    pub cpu_tenths: Option<u32>,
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
fn one_decimal(tenths: u32) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// `0.3%`, or `measuring` until a reading exists.
pub fn format_cpu(tenths: Option<u32>) -> String {
    match tenths {
        Some(value) => format!("{}%", one_decimal(value)),
        None => "measuring".to_string(),
    }
}

/// `20.1 MB`.
pub fn format_megabytes(tenths: u32) -> String {
    format!("{} MB", one_decimal(tenths))
}

/// Label of the single row that shows private, shared and total memory.
pub const MEMORY_LABEL: &str = "Private / Shared / Total";

/// `5.4 MB / 15.2 MB / 20.6 MB`: private, shared and total, in that order.
pub fn format_memory(usage: &ProcessUsage) -> String {
    format!(
        "{} / {} / {}",
        format_megabytes(usage.private_tenth_mb),
        format_megabytes(usage.shared_tenth_mb()),
        format_megabytes(usage.total_tenth_mb)
    )
}

/// Separate the private field from the rest of the first line and any wrapped
/// text. Keep the slash with the neutral text, not the highlighted field.
pub fn memory_spans(text: &str, fits: impl Fn(&str) -> bool) -> (&str, &str, &str) {
    let Some(split) = text.find(" / ") else {
        return ("", text, "");
    };
    if fits(text) {
        return (&text[..split], &text[split..], "");
    }
    // Move the whole total to the next line rather than stranding its unit.
    let mut end = text.rfind(" / ").unwrap_or(split);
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
pub fn process_rows(usage: Option<&ProcessUsage>, elevated: Option<bool>) -> Vec<Row> {
    let privileges = match elevated {
        Some(true) => Row::found("Privileges", "Administrator"),
        Some(false) => Row::found("Privileges", "Standard user"),
        None => Row::missing("Privileges", "n/a"),
    };
    let mut rows = vec![privileges];
    rows.extend(match usage {
        Some(usage) => [
            Row::found("CPU", format_cpu(usage.cpu_tenths)),
            Row::found(MEMORY_LABEL, format_memory(usage)),
        ],
        None => [
            Row::missing("CPU", "n/a"),
            Row::missing(MEMORY_LABEL, "n/a"),
        ],
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 10_000_000;

    fn values(rows: &[Row], label: &str) -> Vec<String> {
        rows.iter()
            .filter(|row| row.label == label)
            .map(|row| row.value.clone())
            .collect()
    }

    #[test]
    fn cpu_is_a_share_of_the_whole_machine() {
        // One fully busy logical processor out of 8 for a second: 12.5%.
        assert_eq!(cpu_tenths(SECOND, SECOND, 8), Some(125));
        // All processors fully busy.
        assert_eq!(cpu_tenths(8 * SECOND, SECOND, 8), Some(1000));
        assert_eq!(cpu_tenths(0, SECOND, 8), Some(0));
    }

    #[test]
    fn cpu_is_unknown_without_elapsed_time_and_never_exceeds_the_machine() {
        assert_eq!(cpu_tenths(5, 0, 4), None);
        assert_eq!(cpu_tenths(100 * SECOND, SECOND, 4), Some(1000));
        assert_eq!(cpu_tenths(SECOND, SECOND, 0), Some(1000), "0 treated as 1");
    }

    #[test]
    fn rounds_memory_to_a_tenth_of_a_megabyte() {
        assert_eq!(tenth_mb(0), 0);
        assert_eq!(tenth_mb(1024 * 1024), 10);
        assert_eq!(tenth_mb(6_500_000), 62);
        assert_eq!(tenth_mb(21_000_000), 200);
    }

    #[test]
    fn formats_for_display() {
        assert_eq!(format_cpu(Some(3)), "0.3%");
        assert_eq!(format_cpu(Some(125)), "12.5%");
        assert_eq!(format_cpu(None), "measuring");
        assert_eq!(format_megabytes(54), "5.4 MB");
        assert_eq!(format_megabytes(201), "20.1 MB");
    }

    fn usage(private_tenth_mb: u32, total_tenth_mb: u32) -> ProcessUsage {
        ProcessUsage {
            cpu_tenths: Some(4),
            private_tenth_mb,
            total_tenth_mb,
        }
    }

    #[test]
    fn shared_is_total_minus_private() {
        assert_eq!(usage(54, 206).shared_tenth_mb(), 152);
        assert_eq!(usage(54, 54).shared_tenth_mb(), 0);
        // A momentary reading where private exceeds total must not wrap around.
        assert_eq!(usage(60, 54).shared_tenth_mb(), 0);
    }

    #[test]
    fn process_rows_show_cpu_and_memory_on_one_line_or_n_a() {
        let rows = process_rows(Some(&usage(54, 206)), Some(false));
        assert_eq!(values(&rows, "CPU"), ["0.4%"]);
        assert_eq!(
            values(&rows, "Private / Shared / Total"),
            ["5.4 MB / 15.2 MB / 20.6 MB"]
        );
        assert_eq!(rows.len(), 3, "privileges, CPU and one memory line");

        let first = ProcessUsage {
            cpu_tenths: None,
            ..usage(54, 206)
        };
        assert_eq!(
            values(&process_rows(Some(&first), Some(false)), "CPU"),
            ["measuring"]
        );

        let unread = process_rows(None, Some(false));
        assert_eq!(unread.len(), 3);
        assert_eq!(values(&unread, "Private / Shared / Total"), ["n/a"]);
        assert_eq!(
            unread.iter().filter(|row| row.missing).count(),
            2,
            "only the two readings are missing; privileges are known"
        );
    }

    #[test]
    fn only_the_private_label_and_amount_are_accented_even_when_the_row_wraps() {
        assert_eq!(
            memory_spans(MEMORY_LABEL, |_| true),
            ("Private", " / Shared / Total", "")
        );
        let value = format_memory(&usage(1234, 2000));
        assert_eq!(
            memory_spans(&value, |_| true),
            ("123.4 MB", " / 76.6 MB / 200.0 MB", "")
        );
        assert_eq!(
            memory_spans(&value, |s| s.len() <= 26),
            ("123.4 MB", " / 76.6 MB", "/ 200.0 MB")
        );
        assert_eq!(memory_spans("n/a", |_| true), ("", "n/a", ""));
    }

    #[test]
    fn privileges_row_says_what_the_window_runs_as() {
        let privileges = |elevated| {
            let rows = process_rows(Some(&usage(54, 206)), elevated);
            assert_eq!(rows[0].label, "Privileges", "shown first");
            (rows[0].value.clone(), rows[0].missing)
        };
        assert_eq!(privileges(Some(true)), ("Administrator".to_string(), false));
        assert_eq!(
            privileges(Some(false)),
            ("Standard user".to_string(), false)
        );
        assert_eq!(privileges(None), ("n/a".to_string(), true));
    }
}
