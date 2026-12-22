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
fn footer_reports_version_and_each_release_check_state_without_checking() {
    let make = |release| footer_status(Some("1.2.3"), &release, Some(false), None, &numbers());

    let never_checked = make(ReleaseStatus::NeverChecked);
    assert_eq!(never_checked.version, "Hardware Info v1.2.3");
    assert_eq!(never_checked.update, "Updates not checked");
    assert_eq!(never_checked.release_tag, None);

    assert_eq!(
        make(ReleaseStatus::Checking).update,
        "Checking for updates..."
    );
    assert_eq!(make(ReleaseStatus::UpToDate).update, "Up to date");
    assert_eq!(
        make(ReleaseStatus::Failed("offline".into())).update,
        "Update check unavailable"
    );

    let newer = make(ReleaseStatus::Newer {
        tag: "v1.3.0".into(),
        published_at: None,
    });
    assert_eq!(newer.update, "Update available: v1.3.0");
    assert_eq!(newer.release_tag.as_deref(), Some("v1.3.0"));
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
    assert_eq!(status.privilege, "Running as Administrator");
    assert_eq!(status.usage, "App CPU: 2.4% | App working set: 5.6 MB");

    let standard = footer_status(
        None,
        &ReleaseStatus::NeverChecked,
        Some(false),
        Some(&usage()),
        &numbers(),
    );
    assert_eq!(standard.version, "Hardware Info version unavailable");
    assert_eq!(standard.privilege, "Running as Standard user");
    assert_eq!(standard.usage, status.usage);
}

// Negative tests
#[test]
fn footer_marks_privilege_and_process_readings_unavailable() {
    let status = footer_status(
        Some("1.2.3"),
        &ReleaseStatus::NeverChecked,
        None,
        None,
        &numbers(),
    );
    assert_eq!(status.privilege, "Privilege state unavailable");
    assert_eq!(
        status.usage,
        "App CPU: unavailable | App working set: unavailable"
    );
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
    assert_eq!(
        status.usage,
        "App CPU: unavailable | App working set: 5.6 MB"
    );
}
