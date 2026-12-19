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
