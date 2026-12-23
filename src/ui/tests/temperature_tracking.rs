use super::*;
use hardware_info::model::{Fan, Group, Snapshot, Temperature};

fn snapshot(temperature: Option<f64>, fan: Option<u32>) -> Snapshot {
    Snapshot {
        temperatures: vec![Temperature {
            id: "sensor-1".into(),
            label: "CPU".into(),
            celsius: temperature,
            group: Group::Cpu,
        }],
        fans: vec![Fan {
            label: "Fan 1".into(),
            rpm: fan,
        }],
        ..Snapshot::default()
    }
}

// Positive tests
#[test]
fn tracking_starts_disabled_and_ignores_readings_until_enabled() {
    let mut tracking = TemperatureTracking::default();
    assert!(!tracking.observe(&snapshot(Some(42.0), Some(1200))));

    assert!(!tracking.enabled());
    assert_eq!(tracking.temperature_range("sensor-1", "CPU"), None);
    assert_eq!(tracking.fan_range("Fan 1", 0), None);

    tracking.set_enabled(true);
    assert!(tracking.enabled());
    assert_eq!(tracking.temperature_range("sensor-1", "CPU"), None);
    assert_eq!(tracking.fan_range("Fan 1", 0), None);
}

#[test]
fn tracks_each_temperature_sensor_and_fan_separately() {
    let mut tracking = TemperatureTracking::default();
    tracking.set_enabled(true);
    assert!(tracking.observe(&Snapshot {
        temperatures: vec![
            Temperature {
                id: "cpu-sensor".into(),
                label: "CPU".into(),
                celsius: Some(44.0),
                group: Group::Cpu,
            },
            Temperature {
                id: "gpu-sensor".into(),
                label: "GPU".into(),
                celsius: Some(51.0),
                group: Group::Gpu,
            },
        ],
        fans: vec![
            Fan {
                label: "Fan 1".into(),
                rpm: Some(900),
            },
            Fan {
                label: "Fan 2".into(),
                rpm: Some(1500),
            },
        ],
        ..Snapshot::default()
    }));

    assert_eq!(
        tracking.temperature_range("cpu-sensor", "CPU"),
        Some(Extrema {
            low: 44.0,
            high: 44.0
        })
    );
    assert_eq!(
        tracking.temperature_range("gpu-sensor", "GPU"),
        Some(Extrema {
            low: 51.0,
            high: 51.0
        })
    );
    assert_eq!(
        tracking.fan_range("Fan 1", 0),
        Some(Extrema {
            low: 900,
            high: 900
        })
    );
    assert_eq!(
        tracking.fan_range("Fan 2", 0),
        Some(Extrema {
            low: 1500,
            high: 1500
        })
    );
}

#[test]
fn repeated_fan_labels_still_track_each_fan_independently() {
    let mut tracking = TemperatureTracking::default();
    tracking.set_enabled(true);
    tracking.observe(&Snapshot {
        fans: vec![
            Fan {
                label: "Fan".into(),
                rpm: Some(900),
            },
            Fan {
                label: "Fan".into(),
                rpm: Some(1700),
            },
        ],
        ..Snapshot::default()
    });
    tracking.observe(&Snapshot {
        fans: vec![
            Fan {
                label: "Fan".into(),
                rpm: Some(700),
            },
            Fan {
                label: "Fan".into(),
                rpm: Some(2300),
            },
        ],
        ..Snapshot::default()
    });

    assert_eq!(
        tracking.fan_range("Fan", 0),
        Some(Extrema {
            low: 700,
            high: 900
        })
    );
    assert_eq!(
        tracking.fan_range("Fan", 1),
        Some(Extrema {
            low: 1700,
            high: 2300
        })
    );
}

#[test]
fn new_valid_readings_expand_both_ends_of_each_range() {
    let mut tracking = TemperatureTracking::default();
    tracking.set_enabled(true);
    assert!(tracking.observe(&snapshot(Some(42.0), Some(1200))));
    assert!(tracking.observe(&snapshot(Some(35.0), Some(800))));
    assert!(tracking.observe(&snapshot(Some(71.0), Some(2400))));
    assert!(!tracking.observe(&snapshot(Some(42.0), Some(1200))));

    assert_eq!(
        tracking.temperature_range("sensor-1", "CPU"),
        Some(Extrema {
            low: 35.0,
            high: 71.0
        })
    );
    assert_eq!(
        tracking.fan_range("Fan 1", 0),
        Some(Extrema {
            low: 800,
            high: 2400
        })
    );
}

// Negative tests
#[test]
fn unavailable_and_non_finite_temperatures_do_not_corrupt_ranges() {
    let mut tracking = TemperatureTracking::default();
    tracking.set_enabled(true);
    assert!(tracking.observe(&snapshot(Some(42.0), Some(1200))));
    assert!(!tracking.observe(&snapshot(None, None)));
    assert!(!tracking.observe(&snapshot(Some(f64::NAN), None)));

    assert_eq!(
        tracking.temperature_range("sensor-1", "CPU"),
        Some(Extrema {
            low: 42.0,
            high: 42.0
        })
    );
    assert_eq!(
        tracking.fan_range("Fan 1", 0),
        Some(Extrema {
            low: 1200,
            high: 1200
        })
    );
}

#[test]
fn disabling_or_reenabling_tracking_discards_the_old_session_range() {
    let mut tracking = TemperatureTracking::default();
    tracking.set_enabled(true);
    tracking.observe(&snapshot(Some(25.0), Some(700)));
    tracking.observe(&snapshot(Some(80.0), Some(2200)));

    tracking.set_enabled(false);
    assert_eq!(tracking.temperature_range("sensor-1", "CPU"), None);
    assert_eq!(tracking.fan_range("Fan 1", 0), None);
    assert!(!tracking.observe(&snapshot(Some(10.0), Some(100))));

    tracking.set_enabled(true);
    assert_eq!(tracking.temperature_range("sensor-1", "CPU"), None);
    assert_eq!(tracking.fan_range("Fan 1", 0), None);
    assert!(tracking.observe(&snapshot(Some(40.0), Some(1300))));
    assert_eq!(
        tracking.temperature_range("sensor-1", "CPU"),
        Some(Extrema {
            low: 40.0,
            high: 40.0
        })
    );
    assert_eq!(
        tracking.fan_range("Fan 1", 0),
        Some(Extrema {
            low: 1300,
            high: 1300
        })
    );

    tracking.reset();
    assert!(!tracking.enabled());
    assert_eq!(tracking.temperature_range("sensor-1", "CPU"), None);
}
