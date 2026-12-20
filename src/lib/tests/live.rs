use super::*;

#[test]
fn speed_scales_with_the_performance_percentage() {
    assert_eq!(effective_mhz(2400.0, 100.0), Some(2400));
    assert_eq!(effective_mhz(2400.0, 50.0), Some(1200));
    assert_eq!(effective_mhz(2400.0, 187.5), Some(4500), "boost");
}

// Negative tests
#[test]
fn implausible_speeds_read_as_absent() {
    assert_eq!(effective_mhz(0.0, 100.0), None);
    assert_eq!(effective_mhz(2400.0, 0.0), None);
    assert_eq!(effective_mhz(2400.0, f64::NAN), None);
    assert_eq!(effective_mhz(5000.0, 400.0), None);
}

// Positive tests
#[test]
fn reads_the_system_memory() {
    let reading = memory_use().expect("Windows reports memory use");
    assert!(reading.total_mb > 0);
    assert!(reading.used_mb <= reading.total_mb);
}
