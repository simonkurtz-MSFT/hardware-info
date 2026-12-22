use super::*;

// Positive tests
#[test]
fn profile_access_stays_in_the_interactive_user_context() {
    let profile =
        UserProfile::interactive().expect("the packaged app runs as its interactive user");
    assert_eq!(profile.impersonation_handle(), 0);
    assert!(profile.duplicate().is_some());
}

// Negative tests
#[test]
fn neither_privilege_handoff_can_launch_a_process() {
    let profile = UserProfile::current().expect("the packaged app has a current user");
    assert!(matches!(start_elevated(0, ""), Err(50)));
    assert_eq!(
        start_standard_user(&profile, ""),
        Err(HandoffError::LaunchFailed(50))
    );
}
