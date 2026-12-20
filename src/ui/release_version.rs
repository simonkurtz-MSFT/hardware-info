//! Strict SemVer validation and precedence for release tags.

use std::cmp::Ordering;

pub const REPOSITORY_URL: &str = "https://github.com/simonkurtz-MSFT/hardware-info";

pub fn release_url(tag: &str) -> Option<String> {
    Version::parse(tag)?;
    Some(format!("{REPOSITORY_URL}/releases/tag/{tag}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version<'a> {
    core: [&'a str; 3],
    prerelease: Option<&'a str>,
}

fn numeric_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_digit())
        && (value.len() == 1 || !value.starts_with('0'))
}

fn identifiers(value: &str, prerelease: bool) -> bool {
    value.split('.').all(|part| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && (!prerelease
                || !part.bytes().all(|b| b.is_ascii_digit())
                || numeric_identifier(part))
    })
}

impl<'a> Version<'a> {
    pub fn parse(tag: &'a str) -> Option<Self> {
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let (version, build) = version.split_once('+').unwrap_or((version, ""));
        if tag.contains('+') && !identifiers(build, false) {
            return None;
        }
        let (core, prerelease) = match version.split_once('-') {
            Some((core, prerelease)) if identifiers(prerelease, true) => (core, Some(prerelease)),
            Some(_) => return None,
            None => (version, None),
        };
        let mut parts = core.split('.');
        let core = [parts.next()?, parts.next()?, parts.next()?];
        if parts.next().is_some() || !core.iter().all(|part| numeric_identifier(part)) {
            return None;
        }
        Some(Self { core, prerelease })
    }

    pub fn is_prerelease(&self) -> bool {
        self.prerelease.is_some()
    }
}

fn compare_number(left: &str, right: &str) -> Ordering {
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

impl Ord for Version<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        for (left, right) in self.core.iter().zip(other.core.iter()) {
            let ordering = compare_number(left, right);
            if ordering != Ordering::Equal {
                return ordering;
            }
        }
        match (self.prerelease, other.prerelease) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(left), Some(right)) => {
                let mut left = left.split('.');
                let mut right = right.split('.');
                loop {
                    match (left.next(), right.next()) {
                        (None, None) => return Ordering::Equal,
                        (None, Some(_)) => return Ordering::Less,
                        (Some(_), None) => return Ordering::Greater,
                        (Some(a), Some(b)) => {
                            let a_numeric = a.bytes().all(|byte| byte.is_ascii_digit());
                            let b_numeric = b.bytes().all(|byte| byte.is_ascii_digit());
                            let order = match (a_numeric, b_numeric) {
                                (true, true) => compare_number(a, b),
                                (true, false) => Ordering::Less,
                                (false, true) => Ordering::Greater,
                                (false, false) => a.cmp(b),
                            };
                            if order != Ordering::Equal {
                                return order;
                            }
                        }
                    }
                }
            }
        }
    }
}

impl PartialOrd for Version<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_valid_single_segment_semver_tags() {
        for tag in ["v1.2.3", "1.0.0-rc.1+build.01", "0.0.0"] {
            assert!(Version::parse(tag).is_some(), "{tag}");
        }
        for tag in [
            "",
            "v",
            "vv1.2.3",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-01",
            "1.2.3-",
            "1.2.3+",
            "1.2.3+one+two",
            "1.2.3/a",
            "1.2.3?x",
            "1.2.3#x",
            "1.2.3%2fother",
            "1.2.3\n",
            "1.2.3-ä",
        ] {
            assert!(Version::parse(tag).is_none(), "{tag:?}");
        }
        assert!(Version::parse("1.2.3-rc.1").unwrap().is_prerelease());
        assert!(!Version::parse("1.2.3+build").unwrap().is_prerelease());
        for tag in [
            "v1.2.3/../../other",
            "v1.2.3?x=1",
            "v1.2.3#fragment",
            "v1.2.3%2fother",
        ] {
            assert_eq!(release_url(tag), None);
        }
        assert_eq!(
            release_url("v1.2.3-rc.1"),
            Some(format!("{REPOSITORY_URL}/releases/tag/v1.2.3-rc.1"))
        );
    }

    #[test]
    fn follows_semver_precedence_without_integer_overflow() {
        let tags = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "999999999999999999999999.0.0",
        ];
        for pair in tags.windows(2) {
            assert!(Version::parse(pair[0]) < Version::parse(pair[1]));
        }
        assert_eq!(
            Version::parse("v1.2.3+first")
                .unwrap()
                .cmp(&Version::parse("1.2.3+second").unwrap()),
            Ordering::Equal
        );
    }
}
