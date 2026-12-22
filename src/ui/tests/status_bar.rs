use super::*;
use crate::usage::ProcessUsage;

fn numbers() -> NumberFormat {
    NumberFormat::invariant()
}

fn usage() -> ProcessUsage {
    ProcessUsage {
        cpu_tenths: Some(24),
        cpu_unavailable: false,
        private_tenth_mb: 21,
        total_tenth_mb: 56,
    }
}

// Positive tests
#[test]
fn footer_shows_newer_release_as_a_link() {
    let make = |release| footer_status(Some("1.2.3"), &release, Some(false), None, &numbers());

    let newer = make(ReleaseStatus::Newer {
        tag: "v1.3.0".into(),
        published_at: None,
    });
    assert_eq!(newer.update.as_deref(), Some("Update v1.3.0"));
    assert_eq!(newer.release_tag.as_deref(), Some("v1.3.0"));
    assert!(!newer.line().contains('\n'));
    assert_eq!(
        newer.line(),
        "v1.2.3 | Update v1.3.0 | Standard | App CPU n/a, Private RAM n/a"
    );
}

#[test]
fn footer_labels_process_usage_and_privilege_state() {
    let status = footer_status(
        Some("1.2.3"),
        &ReleaseStatus::NeverChecked,
        Some(true),
        Some(&usage()),
        &numbers(),
    );
    assert_eq!(status.privilege, "Admin");
    assert_eq!(status.usage, "App CPU 2.4%, Private RAM 2.1 MB");

    let standard = footer_status(
        None,
        &ReleaseStatus::NeverChecked,
        Some(false),
        Some(&usage()),
        &numbers(),
    );
    assert_eq!(standard.version, "Version n/a");
    assert_eq!(standard.privilege, "Standard");
    assert_eq!(standard.usage, status.usage);
}

// Negative tests
#[test]
fn footer_omits_update_status_unless_a_new_release_is_available() {
    for release in [
        ReleaseStatus::NeverChecked,
        ReleaseStatus::Checking,
        ReleaseStatus::UpToDate,
        ReleaseStatus::Failed("offline".into()),
    ] {
        let status = footer_status(Some("1.2.3"), &release, Some(false), None, &numbers());
        assert_eq!(status.update, None);
        assert_eq!(status.release_tag, None);
        assert_eq!(
            status.line(),
            "v1.2.3 | Standard | App CPU n/a, Private RAM n/a"
        );
    }
}

#[test]
fn footer_marks_privilege_and_process_readings_unavailable() {
    let status = footer_status(
        Some("1.2.3"),
        &ReleaseStatus::NeverChecked,
        None,
        None,
        &numbers(),
    );
    assert_eq!(status.privilege, "Privilege n/a");
    assert_eq!(status.usage, "App CPU n/a, Private RAM n/a");
    let cpu_unavailable = ProcessUsage {
        cpu_tenths: None,
        cpu_unavailable: true,
        ..usage()
    };
    let status = footer_status(
        Some("1.2.3"),
        &ReleaseStatus::NeverChecked,
        Some(false),
        Some(&cpu_unavailable),
        &numbers(),
    );
    assert_eq!(status.usage, "App CPU unavailable, Private RAM 2.1 MB");
}
