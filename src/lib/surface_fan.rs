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
            label: format!("Fan {}", index + 1),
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
        ERROR_IO_PENDING, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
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
    pub(super) const FAILED: &str =
        "Surface Serial Hub fan query failed. Restart Hardware Info to retry.";
    pub(super) const TIMEOUT: &str =
        "Surface Serial Hub did not respond in time. Restart Hardware Info to retry.";

    pub(crate) enum SurfaceFans {
        Absent,
        Unavailable(&'static str),
        Active { device: OwnedHandle, count: u16 },
    }

    type QueryDevice<'a> = dyn Fn(&OwnedHandle, Query) -> Result<Option<u16>, &'static str> + 'a;

    impl SurfaceFans {
        pub(crate) fn open() -> Self {
            let (paths, complete) = device_paths(&HUB);
            Self::open_with(paths, complete, is_elevated, open_hub, &query)
        }

        pub(super) fn open_with(
            paths: Vec<Vec<u16>>,
            complete: bool,
            elevated: fn() -> Option<bool>,
            open: fn(&[u16]) -> Option<OwnedHandle>,
            query: &QueryDevice<'_>,
        ) -> Self {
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
            if let Err(note) = check_privileges(elevated()) {
                return Self::Unavailable(note);
            }
            let Some(device) = open(path) else {
                return Self::Unavailable(
                    "Could not open the Surface Serial Hub for read-only access.",
                );
            };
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
            self.read_with(snapshot, &query);
        }

        pub(super) fn read_with(&mut self, snapshot: &mut Snapshot, query: &QueryDevice<'_>) {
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

    pub(super) fn open_hub_with(
        path: &[u16],
        open: impl FnOnce(&[u16], u32) -> std::os::windows::io::RawHandle,
    ) -> Option<OwnedHandle> {
        let handle = open(path, FILE_FLAG_OVERLAPPED);
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: CreateFileW returned a new, valid handle; ownership transfers once.
        Some(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    pub(super) fn open_hub(path: &[u16]) -> Option<OwnedHandle> {
        open_hub_with(path, open_read_only)
    }

    pub(super) struct Transfer {
        pub(super) overlapped: OVERLAPPED,
        pub(super) input: [u8; 7],
        pub(super) output: [u8; 2],
    }

    pub(super) trait HubIo {
        fn create_event(&self) -> Option<OwnedHandle>;
        fn submit(&self, device: HANDLE, transfer: &mut Transfer) -> Result<(), u32>;
        fn wait(&self, event: HANDLE, timeout: u32) -> bool;
        fn cancel(&self, device: HANDLE, transfer: &Transfer);
        fn result(&self, device: HANDLE, transfer: &mut Transfer) -> Result<u32, u32>;
    }

    pub(super) struct WindowsHubIo;

    impl HubIo for WindowsHubIo {
        fn create_event(&self) -> Option<OwnedHandle> {
            // SAFETY: unnamed manual-reset event with default security and no initial signal.
            let event = unsafe { CreateEventW(null(), 1, 0, null()) };
            if event.is_null() {
                return None;
            }
            // SAFETY: the newly created event has one owner and is closed once.
            Some(unsafe { OwnedHandle::from_raw_handle(event) })
        }

        fn submit(&self, device: HANDLE, transfer: &mut Transfer) -> Result<(), u32> {
            let overlapped = &raw mut transfer.overlapped;
            // SAFETY: query_with keeps this heap-allocated transfer and its fixed
            // buffers alive until completion or cancellation; the device was opened
            // read-only and the request uses the fixed seven-byte SAM frame.
            if unsafe {
                DeviceIoControl(
                    device,
                    SEND_COMMAND,
                    transfer.input.as_ptr().cast(),
                    transfer.input.len() as u32,
                    transfer.output.as_mut_ptr().cast(),
                    transfer.output.len() as u32,
                    null_mut(),
                    overlapped,
                )
            } == 0
            {
                // SAFETY: read the calling thread's error immediately after failure.
                Err(unsafe { GetLastError() })
            } else {
                Ok(())
            }
        }

        fn wait(&self, event: HANDLE, timeout: u32) -> bool {
            // SAFETY: query_with owns this live event through the wait.
            unsafe { WaitForSingleObject(event, timeout) == WAIT_OBJECT_0 }
        }

        fn cancel(&self, device: HANDLE, transfer: &Transfer) {
            // SAFETY: the device and pending request remain live until the post-cancel
            // wait confirms completion; query_with retains the transfer allocation.
            unsafe { CancelIoEx(device, &raw const transfer.overlapped) };
        }

        fn result(&self, device: HANDLE, transfer: &mut Transfer) -> Result<u32, u32> {
            let mut returned = 0;
            // SAFETY: this operation completed synchronously or its event was signaled.
            if unsafe {
                GetOverlappedResult(device, &raw mut transfer.overlapped, &mut returned, 0)
            } == 0
            {
                // SAFETY: read the calling thread's error immediately after failure.
                Err(unsafe { GetLastError() })
            } else {
                Ok(returned)
            }
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum TransferState {
        Ready,
        Failed,
        TimedOut,
        StillInFlight,
    }

    pub(super) fn finish_submission(
        submission: Result<(), u32>,
        wait: &dyn Fn(u32) -> bool,
        cancel: &dyn Fn(),
    ) -> TransferState {
        match submission {
            Ok(()) => TransferState::Ready,
            Err(ERROR_IO_PENDING) => {
                if wait(1000) {
                    return TransferState::Ready;
                }
                cancel();
                if wait(250) {
                    TransferState::TimedOut
                } else {
                    TransferState::StillInFlight
                }
            }
            Err(_) => TransferState::Failed,
        }
    }

    pub(super) fn query_with(
        device: &OwnedHandle,
        request: Query,
        io_api: &dyn HubIo,
    ) -> Result<Option<u16>, &'static str> {
        let handle = device.as_raw_handle();
        let event = io_api.create_event().ok_or(FAILED)?;
        let mut io = Box::new(Transfer {
            overlapped: OVERLAPPED {
                hEvent: event.as_raw_handle(),
                ..Default::default()
            },
            input: request.frame(),
            output: [0xff; 2],
        });
        let submission = io_api.submit(handle, &mut io);
        match finish_submission(
            submission,
            &|timeout| io_api.wait(event.as_raw_handle(), timeout),
            &|| io_api.cancel(handle, &io),
        ) {
            TransferState::Ready => {}
            TransferState::Failed => return Err(FAILED),
            TransferState::TimedOut => return Err(TIMEOUT),
            TransferState::StillInFlight => {
                // A stuck driver still owns these addresses. Keep this one transfer
                // alive until process exit; the caller disables the hub on error.
                std::mem::forget(io);
                std::mem::forget(event);
                return Err(TIMEOUT);
            }
        }
        let returned = io_api.result(handle, &mut io).map_err(|_| FAILED)?;
        Ok(io
            .output
            .get(..returned as usize)
            .and_then(|bytes| request.decode(bytes)))
    }

    pub(super) fn query(device: &OwnedHandle, request: Query) -> Result<Option<u16>, &'static str> {
        query_with(device, request, &WindowsHubIo)
    }
}

#[cfg(test)]
#[path = "tests/surface_fan.rs"]
mod tests;
