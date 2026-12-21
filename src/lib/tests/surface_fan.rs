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
    assert_eq!(Query::Count.frame(), [5, 1, 0, 1, 3, 0, 0]);
    assert_eq!(Query::Fan1.frame(), [5, 1, 1, 1, 1, 0, 0]);
    assert_eq!(Query::Fan2.frame(), [5, 1, 2, 1, 1, 0, 0]);
    let mut snapshot = Snapshot::default();
    snapshot.fans.push(Fan {
        label: "ACPI fan 1".into(),
        rpm: None,
    });
    let count = Query::Count.decode(&[1]).unwrap();
    sample_fans(&mut snapshot, count, |q| Ok(q.decode(&[0x80, 0x0c]))).unwrap();
    assert_eq!(
        snapshot.fans,
        [Fan {
            label: "Fan 1".into(),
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

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::surface_fan::platform::{TransferState, finish_submission};
    use crate::win::wide;
    use std::cell::Cell;
    use std::fs::File;
    use std::os::windows::io::OwnedHandle;
    use windows_sys::Win32::Foundation::ERROR_IO_PENDING;

    const PATH: &str = r"\\?\acpi#mshw0084#fixture";
    const QUERY_ERROR: &str = "Fixture hub transaction failed";

    fn fixture_device(path: &[u16]) -> Option<OwnedHandle> {
        assert_eq!(path, wide(PATH));
        Some(
            File::open("NUL")
                .expect("open the Windows null device")
                .into(),
        )
    }

    #[test]
    fn discovery_never_opens_an_ambiguous_unsupported_or_unprivileged_hub() {
        let no_open: fn(&[u16]) -> Option<OwnedHandle> =
            |_| panic!("must not try to open an unapproved hub");
        let no_privilege_check = || panic!("discovery has not selected an eligible hub");
        let no_query = |_: &OwnedHandle, _| panic!("must not query an unopened hub");
        for (paths, complete, expected) in [
            (vec![wide(PATH)], false, "Could not check for"),
            (
                vec![wide(PATH), wide(PATH)],
                true,
                "More than one Surface Serial Hub",
            ),
            (
                vec![wide(r"\\?\ACPI#OTHER#fixture")],
                true,
                "Unsupported Surface Serial Hub",
            ),
        ] {
            let result =
                SurfaceFans::open_with(paths, complete, no_privilege_check, no_open, &no_query);
            assert!(matches!(result, SurfaceFans::Unavailable(note) if note.starts_with(expected)));
        }
        let mut absent =
            SurfaceFans::open_with(vec![], true, no_privilege_check, no_open, &no_query);
        assert!(matches!(absent, SurfaceFans::Absent));
        let mut snapshot = Snapshot {
            fan_note: Some("Fixture ACPI status"),
            ..Snapshot::default()
        };
        absent.read_with(&mut snapshot, &no_query);
        assert_eq!(snapshot.fan_note, Some("Fixture ACPI status"));

        let standard =
            SurfaceFans::open_with(vec![wide(PATH)], true, || Some(false), no_open, &no_query);
        assert!(matches!(standard, SurfaceFans::Unavailable(ELEVATE)));
        let unknown = SurfaceFans::open_with(vec![wide(PATH)], true, || None, no_open, &no_query);
        assert!(matches!(unknown, SurfaceFans::Unavailable(note) if note.contains("not queried")));
    }

    #[test]
    fn an_approved_hub_requires_a_readable_supported_fan_count() {
        let result =
            SurfaceFans::open_with(vec![wide(PATH)], true, || Some(true), |_| None, &|_, _| {
                panic!("cannot query a failed open")
            });
        assert!(
            matches!(result, SurfaceFans::Unavailable(note) if note.contains("read-only access"))
        );
        for (response, expected) in [
            (Ok(Some(0)), "reports no fans"),
            (Ok(None), "unsupported fan count"),
            (Err(QUERY_ERROR), QUERY_ERROR),
        ] {
            let result = SurfaceFans::open_with(
                vec![wide(PATH)],
                true,
                || Some(true),
                fixture_device,
                &|_, query| {
                    assert!(matches!(query, Query::Count));
                    response
                },
            );
            assert!(matches!(result, SurfaceFans::Unavailable(note) if note.contains(expected)));
        }
    }

    #[test]
    fn a_read_failure_disables_further_requests_and_preserves_the_latest_fans() {
        let mut hub = SurfaceFans::open_with(
            vec![wide(PATH)],
            true,
            || Some(true),
            fixture_device,
            &|_, request| Ok(request.decode(&[2])),
        );
        let mut snapshot = Snapshot::default();
        hub.read_with(&mut snapshot, &|_, request| match request {
            Query::Fan1 => Ok(Some(1400)),
            Query::Fan2 => Ok(Some(1800)),
            Query::Count => panic!("the fan count was already read"),
        });
        let before = snapshot.fans.clone();
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].rpm, Some(1400));
        assert_eq!(before[1].rpm, Some(1800));
        let calls = Cell::new(0);
        hub.read_with(&mut snapshot, &|_, request| {
            calls.set(calls.get() + 1);
            match request {
                Query::Fan1 => Ok(Some(2500)),
                Query::Fan2 => Err(QUERY_ERROR),
                Query::Count => panic!("the fan count was already read"),
            }
        });
        assert_eq!(calls.get(), 2);
        assert_eq!(snapshot.fan_note, Some(QUERY_ERROR));
        assert_eq!(snapshot.fans, before);
        hub.read_with(&mut snapshot, &|_, _| panic!("the hub is disabled"));
        assert_eq!(snapshot.fan_note, Some(QUERY_ERROR));
    }

    #[test]
    fn surface_transfer_keeps_pending_buffers_alive_until_the_event_is_signaled() {
        use std::cell::RefCell;

        enum Call {
            Wait(u32),
            Cancel,
        }
        for (submission, waits, expected) in [
            (Ok(()), &[][..], TransferState::Ready),
            (Err(5), &[], TransferState::Failed),
            (Err(ERROR_IO_PENDING), &[true], TransferState::Ready),
            (
                Err(ERROR_IO_PENDING),
                &[false, true],
                TransferState::TimedOut,
            ),
            (
                Err(ERROR_IO_PENDING),
                &[false, false],
                TransferState::StillInFlight,
            ),
        ] {
            let calls = RefCell::new(Vec::new());
            let next = Cell::new(0);
            let result = finish_submission(
                submission,
                &|timeout| {
                    calls.borrow_mut().push(Call::Wait(timeout));
                    let index = next.get();
                    next.set(index + 1);
                    waits[index]
                },
                &|| calls.borrow_mut().push(Call::Cancel),
            );
            assert_eq!(result, expected);
            match waits {
                [] => assert!(calls.borrow().is_empty()),
                [true] => assert!(matches!(calls.borrow().as_slice(), [Call::Wait(1000)])),
                _ => assert!(matches!(
                    calls.borrow().as_slice(),
                    [Call::Wait(1000), Call::Cancel, Call::Wait(250)]
                )),
            }
        }
    }
}
