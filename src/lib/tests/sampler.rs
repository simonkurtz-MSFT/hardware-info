use super::*;
use crate::model::{Fan, Group};

// Positive tests
#[test]
fn a_reported_zero_rpm_is_a_reading_and_skips_the_fallback() {
    let snapshot = Snapshot {
        fans: vec![Fan {
            label: "ACPI fan 1".into(),
            rpm: Some(0),
        }],
        ..Snapshot::default()
    };
    assert_eq!(
        with_fan_fallback(snapshot.clone(), &mut |_| panic!("ACPI provided a reading")),
        snapshot
    );
}

#[test]
fn a_successful_temperature_poll_builds_display_readings() {
    let readings = sample_temperatures(Ok(&mut ()), |_| {
        Ok(vec![
            ("_Total".into(), 3200.0),
            ("\\_TZ.CPUZ".into(), 3000.0),
        ])
    })
    .unwrap();
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].label, "CPUZ");
    assert_eq!(readings[0].group, Group::Cpu);
    assert!(readings[0].celsius.is_some());
}

// Negative tests
#[test]
fn missing_acpi_speed_uses_the_fallback_without_discarding_other_readings() {
    let snapshot = Snapshot {
        fans: vec![Fan {
            label: "ACPI fan 1".into(),
            rpm: None,
        }],
        cpu_mhz: Some(2400),
        ..Snapshot::default()
    };
    let result = with_fan_fallback(snapshot, &mut |reading| {
        assert_eq!(reading.fans[0].rpm, None);
        reading.fan_note = Some("Fixture hub unavailable");
    });
    assert_eq!(result.cpu_mhz, Some(2400));
    assert_eq!(result.fan_note, Some("Fixture hub unavailable"));
}

#[test]
fn temperature_setup_and_poll_errors_stay_distinct_and_a_later_poll_can_recover() {
    let mut setup = "Fixture setup failed".to_owned();
    assert_eq!(
        sample_temperatures::<()>(Err(&mut setup), |_| panic!("no open query")),
        Err("Fixture setup failed".into())
    );
    let mut query = ();
    assert_eq!(
        sample_temperatures(Ok(&mut query), |_| Err("Fixture poll failed".into())),
        Err("Fixture poll failed".into())
    );
    assert_eq!(
        sample_temperatures(Ok(&mut query), |_| Ok(Vec::new())),
        Ok(Vec::new())
    );
}
