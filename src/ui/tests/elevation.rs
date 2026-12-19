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
