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
    use crate::surface_fan::platform::{
        FAILED, HubIo, TIMEOUT, Transfer, TransferState, WindowsHubIo, finish_submission, open_hub,
        open_hub_with, query, query_with,
    };
    use crate::win::wide;
    use std::cell::{Cell, RefCell};
    use std::fs::File;
    use std::os::windows::io::{AsRawHandle, IntoRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;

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

    #[derive(Debug, PartialEq, Eq)]
    enum HubCall {
        CreateEvent,
        Submit,
        Wait(u32),
        Cancel,
        Result,
    }

    struct FakeHubIo {
        event_available: bool,
        submission: Result<(), u32>,
        waits: RefCell<Vec<bool>>,
        result: Result<u32, u32>,
        response: [u8; 2],
        calls: RefCell<Vec<HubCall>>,
    }

    impl FakeHubIo {
        fn new(
            event_available: bool,
            submission: Result<(), u32>,
            waits: &[bool],
            result: Result<u32, u32>,
            response: [u8; 2],
        ) -> Self {
            Self {
                event_available,
                submission,
                waits: RefCell::new(waits.to_vec()),
                result,
                response,
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl HubIo for FakeHubIo {
        fn create_event(&self) -> Option<OwnedHandle> {
            self.calls.borrow_mut().push(HubCall::CreateEvent);
            self.event_available.then(|| {
                File::open("NUL")
                    .expect("open the Windows null device")
                    .into()
            })
        }

        fn submit(
            &self,
            device: *mut std::ffi::c_void,
            transfer: &mut Transfer,
        ) -> Result<(), u32> {
            assert!(!device.is_null());
            assert_eq!(transfer.input, Query::Fan1.frame());
            assert!(!transfer.overlapped.hEvent.is_null());
            assert_eq!(transfer.output, [0xff; 2]);
            transfer.output = self.response;
            self.calls.borrow_mut().push(HubCall::Submit);
            self.submission
        }

        fn wait(&self, _event: *mut std::ffi::c_void, timeout: u32) -> bool {
            self.calls.borrow_mut().push(HubCall::Wait(timeout));
            self.waits.borrow_mut().remove(0)
        }

        fn cancel(&self, device: *mut std::ffi::c_void, _transfer: &Transfer) {
            assert!(!device.is_null());
            self.calls.borrow_mut().push(HubCall::Cancel);
        }

        fn result(
            &self,
            device: *mut std::ffi::c_void,
            _transfer: &mut Transfer,
        ) -> Result<u32, u32> {
            assert!(!device.is_null());
            self.calls.borrow_mut().push(HubCall::Result);
            self.result
        }
    }

    fn query_with_fake(io: &FakeHubIo, request: Query) -> Result<Option<u16>, &'static str> {
        let device = fixture_device(&wide(PATH)).expect("fixture device");
        query_with(&device, request, io)
    }

    // Positive tests
    #[test]
    fn hub_open_uses_an_overlapped_handle_and_rejects_open_failure() {
        let path = wide(PATH);
        assert!(
            open_hub_with(&path, |actual, flags| {
                assert_eq!(actual, path);
                assert_eq!(flags, FILE_FLAG_OVERLAPPED);
                INVALID_HANDLE_VALUE
            })
            .is_none()
        );

        let handle = open_hub_with(&path, |actual, flags| {
            assert_eq!(actual, path);
            assert_eq!(flags, FILE_FLAG_OVERLAPPED);
            File::open("NUL")
                .expect("open the Windows null device")
                .into_raw_handle()
        });
        assert!(handle.is_some());
    }

    #[test]
    fn hub_query_mocks_event_submission_and_completed_response() {
        let io = FakeHubIo::new(true, Ok(()), &[], Ok(2), [0x80, 0x0c]);

        assert_eq!(query_with_fake(&io, Query::Fan1), Ok(Some(3200)));
        assert_eq!(
            *io.calls.borrow(),
            [HubCall::CreateEvent, HubCall::Submit, HubCall::Result]
        );
    }

    #[test]
    fn a_native_hub_event_starts_unsignaled() {
        let event = WindowsHubIo.create_event().expect("create a private event");
        assert!(!WindowsHubIo.wait(event.as_raw_handle(), 0));
    }

    #[test]
    fn a_pending_reply_that_completes_is_decoded_without_cancellation() {
        let pending = FakeHubIo::new(true, Err(ERROR_IO_PENDING), &[true], Ok(2), [0x80, 0x0c]);
        assert_eq!(query_with_fake(&pending, Query::Fan1), Ok(Some(3200)));
        assert_eq!(
            *pending.calls.borrow(),
            [
                HubCall::CreateEvent,
                HubCall::Submit,
                HubCall::Wait(1000),
                HubCall::Result
            ]
        );
    }

    // Negative tests
    #[test]
    fn native_hub_transport_rejects_the_null_device() {
        let device = open_hub(&wide("NUL")).expect("open the Windows null device");
        assert_eq!(query(&device, Query::Fan1), Err(FAILED));
    }

    #[test]
    fn hub_query_reports_event_submission_and_result_errors() {
        let no_event = FakeHubIo::new(false, Ok(()), &[], Ok(2), [0x80, 0x0c]);
        assert_eq!(query_with_fake(&no_event, Query::Fan1), Err(FAILED));
        assert_eq!(*no_event.calls.borrow(), [HubCall::CreateEvent]);

        let rejected = FakeHubIo::new(true, Err(5), &[], Ok(2), [0x80, 0x0c]);
        assert_eq!(query_with_fake(&rejected, Query::Fan1), Err(FAILED));
        assert_eq!(
            *rejected.calls.borrow(),
            [HubCall::CreateEvent, HubCall::Submit]
        );

        let result_error = FakeHubIo::new(true, Ok(()), &[], Err(5), [0x80, 0x0c]);
        assert_eq!(query_with_fake(&result_error, Query::Fan1), Err(FAILED));
        assert_eq!(
            *result_error.calls.borrow(),
            [HubCall::CreateEvent, HubCall::Submit, HubCall::Result]
        );
    }

    // Negative tests
    #[test]
    fn hub_query_cancels_timed_out_io_and_rejects_incomplete_results() {
        let timed_out = FakeHubIo::new(
            true,
            Err(ERROR_IO_PENDING),
            &[false, true],
            Ok(2),
            [0x80, 0x0c],
        );
        assert_eq!(query_with_fake(&timed_out, Query::Fan1), Err(TIMEOUT));
        assert_eq!(
            *timed_out.calls.borrow(),
            [
                HubCall::CreateEvent,
                HubCall::Submit,
                HubCall::Wait(1000),
                HubCall::Cancel,
                HubCall::Wait(250)
            ]
        );

        for returned in [1, 3] {
            let incomplete = FakeHubIo::new(true, Ok(()), &[], Ok(returned), [0x80, 0x0c]);
            assert_eq!(query_with_fake(&incomplete, Query::Fan1), Ok(None));
        }
    }

    // Negative tests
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

    // Negative tests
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
