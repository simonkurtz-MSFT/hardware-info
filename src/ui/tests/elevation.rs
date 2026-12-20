use super::*;

#[test]
fn executable_path_is_available_without_launching_another_program() {
    let path = own_path_string().expect("the running executable has a path");
    assert!(std::path::Path::new(&path).is_absolute());
}

#[test]
fn current_profile_tokens_can_be_duplicated_for_the_handoff_worker() {
    let profile = UserProfile::current().expect("the current process token is queryable");
    let duplicate = profile
        .duplicate()
        .expect("token handles can be duplicated");
    assert_eq!(profile.is_elevated(), duplicate.is_elevated());
}

#[test]
fn standard_launch_inherits_the_callers_desktop() {
    let startup = standard_startup_info();
    assert_eq!(startup.cb as usize, size_of::<STARTUPINFOW>());
    assert!(startup.lpDesktop.is_null());
}

#[test]
fn native_child_inspection_accepts_this_running_executable_without_launching() {
    // SAFETY: the current-process pseudo-handle is valid and is duplicated into
    // an owned handle so the fixture cannot close the pseudo-handle itself.
    let current = unsafe { GetCurrentProcess() };
    let process = duplicate_handle(current).expect("duplicate the current process");
    // SAFETY: process remains live throughout this read-only call.
    let process_id = unsafe { GetProcessId(process.get()) };
    assert_ne!(process_id, 0);
    let child = ChildProcess {
        process,
        process_id,
    };
    assert_eq!(child.process_id(), std::process::id());
    assert_eq!(child.is_running(), Ok(true));
    assert!(child.is_own_executable());
    let profile = UserProfile::from_process(current).expect("read the current token");
    let elevated = profile.is_elevated().expect("determine token elevation");
    assert_eq!(child.is_elevated(), Some(elevated));
}

#[test]
fn native_inspection_rejects_a_handle_that_is_not_a_process_or_token() {
    use std::os::windows::io::IntoRawHandle;

    let file = std::fs::File::open("NUL").expect("open the Windows null device");
    let process = OwnedHandle::new(file.into_raw_handle()).expect("take ownership of the handle");
    assert!(UserProfile::from_process(process.get()).is_none());
    assert!(UserProfile::from_token(process.get()).is_none());
    let child = ChildProcess {
        process,
        process_id: 0,
    };
    assert!(!child.is_own_executable());
    assert_eq!(child.is_elevated(), None);
}

fn fixture_arguments() -> String {
    handoff::arguments(handoff::HandoffRequest {
        settings: crate::settings::Settings::default(),
        reset: false,
    })
}

fn duplicated_process() -> HANDLE {
    // SAFETY: the current-process pseudo-handle is valid and never closed here.
    let current = unsafe { GetCurrentProcess() };
    std::mem::ManuallyDrop::new(duplicate_handle(current).expect("duplicate the test process"))
        .get()
}

pub(crate) fn current_child_fixture() -> ChildProcess {
    ChildProcess {
        process: OwnedHandle::new(duplicated_process()).expect("the test process is live"),
        process_id: std::process::id(),
    }
}

fn duplicated_thread() -> HANDLE {
    use windows_sys::Win32::System::Threading::GetCurrentThread;

    // SAFETY: the current-thread pseudo-handle is valid and never closed here.
    let thread = unsafe { GetCurrentThread() };
    std::mem::ManuallyDrop::new(duplicate_handle(thread).expect("duplicate test thread")).get()
}

#[test]
fn elevated_launch_uses_own_path_and_requires_a_verified_process_handle() {
    fn successful_launch(info: SHELLEXECUTEINFOW) -> Result<HANDLE, u32> {
        with_elevation_apartment(info, inspect_request)
    }

    fn inspect_request(info: SHELLEXECUTEINFOW) -> Result<HANDLE, u32> {
        fn check_wide(pointer: *const u16, expected: &[u16]) {
            assert!(!pointer.is_null());
            for (index, &unit) in expected.iter().enumerate() {
                // SAFETY: prior matching units were nonzero, so this remains in the buffer.
                let actual = unsafe { pointer.add(index).read() };
                assert_eq!(actual, unit);
            }
        }

        assert_eq!(info.hwnd as usize, 123);
        assert_eq!(info.fMask, SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC);
        check_wide(info.lpVerb, &wide("runas"));
        check_wide(info.lpFile, &own_path().unwrap());
        check_wide(info.lpParameters, &wide(&fixture_arguments()));
        Ok(duplicated_process())
    }

    let arguments = fixture_arguments();
    let child = start_elevated_with(123, &arguments, successful_launch).unwrap();
    assert_eq!(child.process_id(), std::process::id());
    assert!(child.is_own_executable());
    assert_eq!(
        start_elevated_with(0, &arguments, |_| Err(1223)).err(),
        Some(1223)
    );
    assert_eq!(
        start_elevated_with(0, &arguments, |_| Ok(null_mut())).err(),
        Some(6)
    );
    assert!(
        start_elevated_with(0, &arguments, |_| {
            use std::os::windows::io::IntoRawHandle;
            Ok(std::fs::File::open("NUL").unwrap().into_raw_handle())
        })
        .is_err()
    );
}

#[test]
fn a_conflicting_com_apartment_prevents_the_elevated_shell_call() {
    use windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows_sys::Win32::System::Com::COINIT_MULTITHREADED;

    std::thread::spawn(|| {
        // SAFETY: this dedicated test thread owns its COM initialization.
        let result = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        assert!(result >= 0);
        let result = start_elevated_with(0, &fixture_arguments(), |info| {
            with_elevation_apartment(info, |_| panic!("must not launch after COM failure"))
        });
        // SAFETY: balance the test thread's successful CoInitializeEx call.
        unsafe { CoUninitialize() };
        assert_eq!(result.err(), Some(RPC_E_CHANGED_MODE as u32));
    })
    .join()
    .unwrap();
}

#[test]
fn standard_launch_quotes_only_the_own_executable_and_propagates_launch_failures() {
    let arguments = fixture_arguments();
    let child = start_standard_user_with(&arguments, &|path, line, startup, process| {
        assert_eq!(path, own_path().unwrap());
        let expected = wide(&format!("\"{}\" {arguments}", own_path_string().unwrap()));
        assert_eq!(line, expected);
        assert_eq!(startup.cb as usize, size_of::<STARTUPINFOW>());
        assert!(startup.lpDesktop.is_null());
        process.hThread = duplicated_thread();
        process.hProcess = duplicated_process();
        process.dwProcessId = std::process::id();
        Ok(())
    })
    .unwrap();
    assert_eq!(child.process_id(), std::process::id());
    assert_eq!(
        start_standard_user_with(&arguments, &|_, _, _, _| Err(1314)).err(),
        Some(HandoffError::StandardLaunchFailed(1314))
    );
    assert_eq!(
        start_standard_user_with(&arguments, &|_, _, _, process| {
            process.hThread = duplicated_thread();
            Ok(())
        })
        .err(),
        Some(HandoffError::StandardLaunchFailed(6))
    );
}

#[test]
fn standard_launch_rejects_an_unknown_profile_token() {
    use std::os::windows::io::IntoRawHandle;

    let invalid_token = || {
        let handle = std::fs::File::open("NUL").unwrap().into_raw_handle();
        OwnedHandle::new(handle).unwrap()
    };
    let profile = UserProfile {
        primary: invalid_token(),
        impersonation: invalid_token(),
    };
    assert_eq!(
        start_standard_user(&profile, &fixture_arguments()).err(),
        Some(HandoffError::StandardTokenUnknown)
    );
}

#[test]
#[ignore = "requires an elevated interactive session and starts this test executable"]
fn elevated_process_can_start_the_test_executable_as_standard_user() {
    let current = UserProfile::current().expect("the current process token is queryable");
    assert_eq!(current.is_elevated(), Some(true), "run this test elevated");
    let profile = UserProfile::interactive().expect("the interactive shell token is available");
    assert_eq!(profile.is_elevated(), Some(false));
    let child = start_standard_user(
        &profile,
        "--exact elevation::tests::standard_user_handoff_child --ignored",
    )
    .expect("standard-user launch failed");
    assert!(
        child.is_own_executable(),
        "launched an unexpected executable"
    );
    assert_eq!(
        child.is_elevated(),
        Some(false),
        "child must run as standard user"
    );
    match child.wait_for_exit(15_000) {
        Ok(true) => {}
        result => {
            let cleanup = handoff::cleanup_child(&child);
            panic!("test child did not exit: {result:?}; cleanup: {cleanup:?}");
        }
    }
}

#[test]
#[ignore = "helper launched by the elevated handoff test"]
fn standard_user_handoff_child() {
    std::thread::sleep(std::time::Duration::from_secs(3));
}
