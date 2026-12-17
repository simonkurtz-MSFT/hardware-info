//! Arithmetic and formatting for this program's own CPU and memory use. Pure
//! functions; the Windows readers live in `process.rs`.

use crate::model::ProcessUsage;

const BYTES_PER_MB: f64 = 1024.0 * 1024.0;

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

/// `20.1 MB (6.2 MB private)`.
pub fn format_memory(usage: &ProcessUsage) -> String {
    format!(
        "{} ({} private)",
        format_megabytes(usage.working_set_tenth_mb),
        format_megabytes(usage.private_tenth_mb)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 10_000_000;

    #[test]
    fn cpu_is_a_share_of_the_whole_machine() {
        // One fully busy logical processor out of 14 for a second: ~7.1%.
        assert_eq!(cpu_tenths(SECOND, SECOND, 14), Some(71));
        // All processors fully busy.
        assert_eq!(cpu_tenths(14 * SECOND, SECOND, 14), Some(1000));
        assert_eq!(cpu_tenths(0, SECOND, 14), Some(0));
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
        let usage = ProcessUsage {
            cpu_tenths: None,
            working_set_tenth_mb: 201,
            private_tenth_mb: 62,
        };
        assert_eq!(format_memory(&usage), "20.1 MB (6.2 MB private)");
    }
}
