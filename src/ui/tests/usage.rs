use super::*;

fn format_cpu(value: Option<u32>) -> String {
    super::format_cpu(value, &NumberFormat::invariant())
}

fn format_megabytes(value: u32) -> String {
    super::format_megabytes(value, &NumberFormat::invariant())
}

fn format_memory(usage: &ProcessUsage) -> String {
    super::format_memory(usage, &NumberFormat::invariant())
}

fn process_rows(usage: Option<&ProcessUsage>, elevated: Option<bool>) -> Vec<Row> {
    super::process_rows(usage, elevated, &NumberFormat::invariant())
}

// Positive tests
#[test]
fn process_usage_uses_regional_grouping_and_decimal_separator() {
    let de = NumberFormat::new(".", ",", "3;0").unwrap();
    assert_eq!(super::format_megabytes(12_345, &de), "1.234,5 MB");
    assert_eq!(super::format_cpu(Some(125), &de), "12,5%");
}

const SECOND: u64 = 10_000_000;

fn values(rows: &[Row], label: &str) -> Vec<String> {
    rows.iter()
        .filter(|row| row.label == label)
        .map(|row| row.value.clone())
        .collect()
}

// Positive tests
#[test]
fn cpu_is_a_share_of_the_whole_machine() {
    // One fully busy logical processor out of 8 for a second: 12.5%.
    assert_eq!(cpu_tenths(SECOND, SECOND, 8), Some(125));
    // All processors fully busy.
    assert_eq!(cpu_tenths(8 * SECOND, SECOND, 8), Some(1000));
    assert_eq!(cpu_tenths(0, SECOND, 8), Some(0));
}

// Negative tests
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
        cpu_unavailable: false,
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
    let cpu_unavailable = ProcessUsage {
        cpu_tenths: None,
        cpu_unavailable: true,
        ..usage(54, 206)
    };
    assert_eq!(
        values(&process_rows(Some(&cpu_unavailable), Some(false)), "CPU"),
        ["unavailable"]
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
    let custom = "1 / 234,5 MB / 0,0 MB / 1 / 234,5 MB";
    assert_eq!(
        memory_spans(custom, |_| true),
        ("1 / 234,5 MB", " / 0,0 MB / 1 / 234,5 MB", "")
    );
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
