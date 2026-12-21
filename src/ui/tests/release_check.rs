use super::*;

#[test]
fn semver_comparison_accepts_stable_tags_and_rejects_prereleases() {
    assert!(parse_semver("1.2.3").unwrap() > parse_semver("1.2.2").unwrap());
    assert_eq!(
        parse_semver("v2.0.0"),
        Some(SemVer {
            major: 2,
            minor: 0,
            patch: 0
        })
    );
    assert_eq!(parse_semver("1.2.3-beta.1"), None);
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
        newest_stable_release(body, "1.0.0"),
        Some(("v1.8.0".to_string(), Some("2026-03-01".to_string())))
    );
}

#[test]
fn release_parser_reports_no_newer_regular_release() {
    let body = r#"[
        {"tag_name":"v1.0.0","draft":false,"prerelease":false,"published_at":"2026-01-01"}
    ]"#;
    assert_eq!(newest_stable_release(body, "1.0.0"), None);
}

#[test]
fn release_url_tag_rejects_queries_fragments_and_extra_segments() {
    assert!(valid_tag("v1.2.3"));
    assert!(!valid_tag("v1.2.3/evil"));
    assert!(!valid_tag("v1.2.3?download=1"));
    assert!(!valid_tag("v1.2.3#bad"));
}
