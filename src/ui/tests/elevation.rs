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
