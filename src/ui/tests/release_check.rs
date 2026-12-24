use super::*;
use crate::settings::ReleaseCheckMode;

// Positive tests
#[test]
fn semver_comparison_accepts_stable_tags_and_rejects_prereleases() {
    assert!(
        semver_cmp(
            &parse_semver("1.2.3").unwrap(),
            &parse_semver("1.2.2").unwrap()
        )
        .is_gt()
    );
    assert_eq!(
        parse_semver("v2.0.0"),
        Some(SemVer {
            major: 2,
            minor: 0,
            patch: 0,
            prerelease: None,
        })
    );
    assert_eq!(
        parse_semver("1.2.3-beta.1"),
        Some(SemVer {
            major: 1,
            minor: 2,
            patch: 3,
            prerelease: Some(vec!["beta".to_string(), "1".to_string()]),
        })
    );
    assert_eq!(parse_semver("latest"), None);
}

#[test]
fn release_parser_ignores_drafts_prereleases_malformed_tags_and_old_versions() {
    let body = r#"[
        {"tag_name":"v2.0.0","draft":true,"prerelease":false,"published_at":"2026-01-01"},
        {"tag_name":"v1.9.0","draft":false,"prerelease":true,"published_at":"2026-02-01"},
        {"tag_name":"v1.8.0","draft":false,"prerelease":false,"published_at":"2026-03-01"},
        {"tag_name":"garbage","draft":false,"prerelease":false,"published_at":"2026-04-01"}
    ]"#;
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::Release),
        Some(("v1.8.0".to_string(), Some("2026-03-01".to_string())))
    );
}

#[test]
fn release_parser_reports_no_newer_regular_release() {
    let body = r#"[
        {"tag_name":"v1.0.0","draft":false,"prerelease":false,"published_at":"2026-01-01"}
    ]"#;
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::Release),
        None
    );
}

#[test]
fn release_parser_includes_prereleases_only_when_opted_in() {
    let body = r#"[
        {"tag_name":"v1.1.0-beta.1","draft":false,"prerelease":true,"published_at":"2026-05-01"},
        {"tag_name":"v1.0.0","draft":false,"prerelease":false,"published_at":"2026-01-01"}
    ]"#;
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::Release),
        None
    );
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::PreRelease),
        Some(("v1.1.0-beta.1".to_string(), Some("2026-05-01".to_string())))
    );
    assert_eq!(newest_release(body, "1.0.0", ReleaseCheckMode::Off), None);
}

#[test]
fn prerelease_mode_selects_the_newest_stable_or_prerelease_by_precedence() {
    let body = r#"[
        {"tag_name":"v1.3.1","draft":false,"prerelease":false,"published_at":"2026-06-01"},
        {"tag_name":"v1.3.1-rc.1","draft":false,"prerelease":true,"published_at":"2026-07-01"}
    ]"#;
    assert_eq!(
        newest_release(body, "1.3.0", ReleaseCheckMode::PreRelease),
        Some(("v1.3.1".to_string(), Some("2026-06-01".to_string())))
    );
    assert_eq!(
        newest_release(body, "1.3.1-rc.1", ReleaseCheckMode::PreRelease),
        Some(("v1.3.1".to_string(), Some("2026-06-01".to_string())))
    );
    assert_eq!(
        newest_release(body, "1.3.1", ReleaseCheckMode::PreRelease),
        None
    );

    let newer_prerelease = r#"[
        {"tag_name":"v1.4.0-beta.1","draft":false,"prerelease":true},
        {"tag_name":"v1.3.1","draft":false,"prerelease":false}
    ]"#;
    assert_eq!(
        newest_release(newer_prerelease, "1.3.0", ReleaseCheckMode::PreRelease),
        Some(("v1.4.0-beta.1".to_string(), None))
    );
    assert_eq!(
        newest_release(newer_prerelease, "1.3.0", ReleaseCheckMode::Release),
        Some(("v1.3.1".to_string(), None))
    );
}

// Negative tests
#[test]
fn release_parser_ignores_tags_whose_prerelease_flag_disagrees_with_semver() {
    let body = r#"[
        {"tag_name":"v4.0.0","draft":true,"prerelease":false,"published_at":"2026-07-01"},
        {"tag_name":"v3.0.0-beta.1","draft":false,"prerelease":false,"published_at":"2026-06-01"},
        {"tag_name":"v2.0.0","draft":false,"prerelease":true,"published_at":"2026-05-01"}
    ]"#;
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::Release),
        None
    );
    assert_eq!(
        newest_release(body, "1.0.0", ReleaseCheckMode::PreRelease),
        None
    );
}

#[test]
fn release_url_tag_rejects_queries_fragments_and_extra_segments() {
    assert!(valid_tag("v1.2.3"));
    assert!(!valid_tag("v1.2.3/evil"));
    assert!(!valid_tag("v1.2.3?download=1"));
    assert!(!valid_tag("v1.2.3#bad"));
}
