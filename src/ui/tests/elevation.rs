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
