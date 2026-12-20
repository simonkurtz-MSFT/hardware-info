use super::*;
use std::time::Duration;

// Positive and negative: measure only this process, with no expectation
// about its actual CPU load or memory footprint.
#[test]
fn resetting_the_meter_requires_a_new_cpu_baseline() {
    let mut meter = ProcessMeter::new(1);
    let first = meter.read().expect("working set of the test process");
    assert_eq!(first.cpu_tenths, None);
    assert!(first.private_tenth_mb <= first.total_tenth_mb);
    let (time, cpu) = meter.last.expect("CPU baseline of the test process");
    meter.last = Some((time - Duration::from_secs(1), cpu));
    let second = meter.read().expect("working set of the test process");
    assert!(second.cpu_tenths.is_some_and(|cpu| cpu <= 1000));
    meter.reset();
    assert_eq!(meter.read().unwrap().cpu_tenths, None);
}
