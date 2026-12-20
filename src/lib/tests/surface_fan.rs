use super::*;

#[test]
fn only_known_elevated_tokens_may_query_the_hub() {
    assert!(check_privileges(Some(true)).is_ok());
    assert!(
        check_privileges(Some(false))
            .unwrap_err()
            .contains("Administrator may")
    );
    assert!(check_privileges(None).unwrap_err().contains("not queried"));
}

// Positive tests
#[test]
fn queries_only_reported_instances_and_replaces_unmapped_acpi_rows() {
    let mut snapshot = Snapshot::default();
    snapshot.fans.push(Fan {
        label: "ACPI fan 1".into(),
        rpm: None,
    });
    let count = Query::Count.decode(&[1]).unwrap();
    sample_fans(&mut snapshot, count, |q| {
        assert_eq!(q.frame(), [5, 1, 1, 1, 1, 0, 0]);
        Ok(q.decode(&[0x80, 0x0c]))
    })
    .unwrap();
    assert_eq!(
        snapshot.fans,
        [Fan {
            label: "Surface fan 1".into(),
            rpm: Some(3200)
        }]
    );
    assert!(
        crate::report::fan_explanation(&snapshot)
            .unwrap()
            .contains("stale")
    );

    sample_fans(&mut snapshot, 2, |q| {
        Ok(q.decode(if matches!(q, Query::Fan1) {
            &[0xff, 0xff]
        } else {
            &[0, 0]
        }))
    })
    .unwrap();
    assert_eq!(snapshot.fans[0].rpm, None);
    assert_eq!(snapshot.fans[1].rpm, Some(0));
    assert_eq!(snapshot.fan_note, Some(INVALID));
}

// Negative tests
#[test]
fn a_transport_failure_preserves_acpi_and_stops_further_queries() {
    let mut snapshot = Snapshot::default();
    snapshot.fans.push(Fan {
        label: "ACPI fan 1".into(),
        rpm: None,
    });
    let result = sample_fans(&mut snapshot, 2, |q| {
        assert!(matches!(q, Query::Fan1));
        Err("timeout")
    });
    assert_eq!(result, Err("timeout"));
    assert_eq!(snapshot.fans[0].label, "ACPI fan 1");
    assert!(!snapshot.has_fan_speed());
}

// Negative tests
#[test]
fn rejects_malformed_or_unsupported_replies() {
    assert_eq!(Query::Count.decode(&[0]), Some(0));
    assert_eq!(Query::Count.decode(&[2]), Some(2));
    for bytes in [&[][..], &[3], &[1, 0]] {
        assert_eq!(Query::Count.decode(bytes), None);
    }
    for bytes in [&[][..], &[0], &[1, 0, 0], &30_001u16.to_le_bytes()] {
        assert_eq!(Query::Fan1.decode(bytes), None);
    }
}
