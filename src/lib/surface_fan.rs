//! Read-only Surface System Aggregator Module (SAM) fan queries.
//! Protocol references and limitations: docs/sensors.md#surface-serial-hub.

use crate::model::{Fan, Snapshot};

const ELEVATE: &str =
    "Running Hardware Info as Administrator may reveal fan speed through the Surface Serial Hub.";
const CACHED: &str =
    "Surface firmware can report stale RPM. Zero does not confirm the fan has stopped.";
const INVALID: &str =
    "Invalid Surface fan reading. Other RPM may be stale; zero does not confirm a stopped fan.";

fn check_privileges(elevated: Option<bool>) -> Result<(), &'static str> {
    match elevated {
        Some(true) => Ok(()),
        Some(false) => Err(ELEVATE),
        None => Err("Could not verify administrator rights. Surface Serial Hub was not queried."),
    }
}

#[derive(Clone, Copy)]
enum Query {
    Count,
    Fan1,
    Fan2,
}

impl Query {
    /// Category, target, instance, response flag, command, empty payload length.
    fn frame(self) -> [u8; 7] {
        match self {
            Self::Count => [5, 1, 0, 1, 3, 0, 0],
            Self::Fan1 => [5, 1, 1, 1, 1, 0, 0],
            Self::Fan2 => [5, 1, 2, 1, 1, 0, 0],
        }
    }

    fn decode(self, bytes: &[u8]) -> Option<u16> {
        match (self, bytes) {
            (Self::Count, [count @ 0..=2]) => Some(u16::from(*count)),
            (Self::Fan1 | Self::Fan2, [lo, hi]) => {
                let rpm = u16::from_le_bytes([*lo, *hi]);
                (rpm <= 30_000).then_some(rpm)
            }
            _ => None,
        }
    }
}

fn sample_fans(
    snapshot: &mut Snapshot,
    count: u16,
    mut query: impl FnMut(Query) -> Result<Option<u16>, &'static str>,
) -> Result<(), &'static str> {
    let mut speeds = [None; 2];
    let speeds = &mut speeds[..usize::from(count)];
    for (rpm, fan) in speeds.iter_mut().zip([Query::Fan1, Query::Fan2]) {
        *rpm = query(fan)?;
    }
    // ACPI and SAM fan numbers have no defined correspondence. Replace
    // unavailable ACPI rows only after the hub transactions complete.
    snapshot.fans.clear();
    snapshot.fan_note = Some(if speeds.contains(&None) {
        INVALID
    } else {
        CACHED
    });
    for (index, rpm) in speeds.iter().enumerate() {
        snapshot.fans.push(Fan {
            label: format!("Surface fan {}", index + 1),
            rpm: rpm.map(u32::from),
        });
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) use platform::SurfaceFans;

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        ERROR_IO_PENDING, GetLastError, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
    use windows_sys::Win32::System::IO::{
        CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows_sys::core::GUID;

    use super::{Query, Snapshot, check_privileges, sample_fans};
    use crate::fan::{device_paths, open_read_only};
    use crate::win::{is_elevated, string_from_wide_buf};

    const HUB: GUID = GUID::from_u128(0x99bbc337_05d6_4819_b648_39589febb93e);
    const SEND_COMMAND: u32 = 0x0400_1c48;
    const FAILED: &str = "Surface Serial Hub fan query failed. Restart Hardware Info to retry.";
    const TIMEOUT: &str =
        "Surface Serial Hub did not respond in time. Restart Hardware Info to retry.";

    pub(crate) enum SurfaceFans {
        Absent,
        Unavailable(&'static str),
        Active { device: OwnedHandle, count: u16 },
    }

    impl SurfaceFans {
        pub(crate) fn open() -> Self {
            let (paths, complete) = device_paths(&HUB);
            if !complete {
                return Self::Unavailable("Could not check for a Surface Serial Hub.");
            }
            if paths.is_empty() {
                return Self::Absent;
            }
            let [path] = paths.as_slice() else {
                return Self::Unavailable(
                    "More than one Surface Serial Hub found. None was queried.",
                );
            };
            if !string_from_wide_buf(path)
                .to_ascii_uppercase()
                .starts_with(r"\\?\ACPI#MSHW0084#")
            {
                return Self::Unavailable("Unsupported Surface Serial Hub configuration.");
            }
            if let Err(note) = check_privileges(is_elevated()) {
                return Self::Unavailable(note);
            }
            let handle = open_read_only(path, FILE_FLAG_OVERLAPPED);
            if handle == INVALID_HANDLE_VALUE {
                return Self::Unavailable(
                    "Could not open the Surface Serial Hub for read-only access.",
                );
            }
            // SAFETY: CreateFileW returned a new, valid handle; ownership transfers once.
            let device = unsafe { OwnedHandle::from_raw_handle(handle) };
            match query(&device, Query::Count) {
                Ok(Some(0)) => Self::Unavailable("Surface Serial Hub reports no fans."),
                Ok(Some(count)) => Self::Active { device, count },
                Ok(None) => {
                    Self::Unavailable("Surface Serial Hub returned an unsupported fan count.")
                }
                Err(note) => Self::Unavailable(note),
            }
        }

        pub(crate) fn read(&mut self, snapshot: &mut Snapshot) {
            match self {
                Self::Absent => (),
                Self::Unavailable(note) => snapshot.fan_note = Some(note),
                Self::Active { device, count } => {
                    if let Err(note) = sample_fans(snapshot, *count, |fan| query(device, fan)) {
                        snapshot.fan_note = Some(note);
                        *self = Self::Unavailable(note);
                    }
                }
            }
        }
    }

    struct Transfer {
        overlapped: OVERLAPPED,
        input: [u8; 7],
        output: [u8; 2],
    }

    fn query(device: &OwnedHandle, request: Query) -> Result<Option<u16>, &'static str> {
        let handle = device.as_raw_handle();
        // SAFETY: unnamed, manual-reset event with default security and no initial signal.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(FAILED);
        }
        // SAFETY: the new event is owned here and closed once.
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let mut io = Box::new(Transfer {
            overlapped: OVERLAPPED {
                hEvent: event.as_raw_handle(),
                ..Default::default()
            },
            input: request.frame(),
            output: [0xff; 2],
        });
        let overlapped = &raw mut io.overlapped;
        // SAFETY: the buffers and OVERLAPPED have stable addresses and remain live
        // until completion, including on cancellation. Only one request is in flight.
        let ok = unsafe {
            DeviceIoControl(
                handle,
                SEND_COMMAND,
                io.input.as_ptr().cast(),
                io.input.len() as u32,
                io.output.as_mut_ptr().cast(),
                io.output.len() as u32,
                null_mut(),
                overlapped,
            )
        };
        if ok == 0 {
            // SAFETY: read the calling thread's error immediately after the failed call.
            if unsafe { GetLastError() } != ERROR_IO_PENDING {
                return Err(FAILED);
            }
            // SAFETY: this request exclusively owns the event and OVERLAPPED.
            if unsafe { WaitForSingleObject(event.as_raw_handle(), 1000) } != WAIT_OBJECT_0 {
                // SAFETY: cancellation can race completion; in either case wait for the
                // event before releasing anything the driver might still reference.
                unsafe { CancelIoEx(handle, overlapped) };
                // SAFETY: the event remains live even if cancellation failed.
                if unsafe { WaitForSingleObject(event.as_raw_handle(), 250) } != WAIT_OBJECT_0 {
                    // A stuck driver still owns these addresses. Keep this one transfer
                    // alive until process exit; the caller disables the hub on error.
                    std::mem::forget(io);
                    std::mem::forget(event);
                }
                return Err(TIMEOUT);
            }
        }
        let mut returned = 0;
        // SAFETY: the operation completed synchronously or signaled its event.
        if unsafe { GetOverlappedResult(handle, overlapped, &mut returned, 0) } == 0 {
            return Err(FAILED);
        }
        Ok(io
            .output
            .get(..returned as usize)
            .and_then(|bytes| request.decode(bytes)))
    }
}

#[cfg(test)]
mod tests {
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
}
