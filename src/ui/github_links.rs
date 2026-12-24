//! The owner's approved, explicitly activated About link handoffs.
#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::ptr::null;
use std::{iter::once, os::windows::ffi::OsStrExt};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use hardware_info::win::wide;

use crate::menu::{AUTHOR_WEBSITE_URL, PRIVACY_POLICY_URL, SOURCE_CODE_URL};

/// Called only after the About website command is explicitly activated.
pub fn open_author_website(owner: HWND) -> Result<(), isize> {
    let verb = wide("open");
    let destination = wide(AUTHOR_WEBSITE_URL);
    // SAFETY: both strings are terminated and live through the call. The
    // destination is fixed HTTPS, with no parameters or working directory.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}

/// Called only after the About source-code command is explicitly activated.
pub fn open_source_code(owner: HWND) -> Result<(), isize> {
    let verb = wide("open");
    let destination = wide(SOURCE_CODE_URL);
    // SAFETY: both strings are terminated and live through the call. The
    // destination is the fixed HTTPS repository URL, with no parameters.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}

/// Opens the packaged privacy policy, or this build's fixed GitHub copy when
/// `privacy.txt` is absent beside the executable.
pub fn open_privacy_policy(owner: HWND) -> Result<(), isize> {
    let destination = std::env::current_exe()
        .ok()
        .map(|executable| privacy_policy_target(&executable))
        .unwrap_or(PrivacyPolicyTarget::GitHub);
    let destination = match destination {
        PrivacyPolicyTarget::Local(path) => path
            .as_os_str()
            .encode_wide()
            .chain(once(0))
            .collect::<Vec<_>>(),
        PrivacyPolicyTarget::GitHub => wide(PRIVACY_POLICY_URL),
    };
    let verb = wide("open");
    // SAFETY: the selected destination is either the fixed versioned HTTPS
    // policy URL or a NUL-terminated path derived beside this executable.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}

/// Opens the packaged plain-text license, or the checked-in license in a
/// development build.
pub fn open_license(owner: HWND) -> Result<(), isize> {
    let executable = std::env::current_exe().ok();
    let target = executable
        .as_deref()
        .map(license_target)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("LICENSE"));
    let destination = target
        .as_os_str()
        .encode_wide()
        .chain(once(0))
        .collect::<Vec<_>>();
    let verb = wide("open");
    // SAFETY: the terminated path is either beside the executable or the
    // repository's checked-in LICENSE, and all strings live through the call.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}

/// Opens only a validated `/releases/tag/<SemVer>` page on this repository.
pub fn open_release(owner: HWND, tag: &str) -> Result<(), isize> {
    if !valid_release_tag(tag) {
        return Err(-1);
    }
    let destination =
        format!("https://github.com/simonkurtz-MSFT/hardware-info/releases/tag/{tag}");
    let verb = wide("open");
    let destination = wide(&destination);
    // SAFETY: strings are NUL-terminated and live through the call; the
    // destination was validated to contain one repository-local SemVer segment.
    let result = unsafe {
        ShellExecuteW(
            owner,
            verb.as_ptr(),
            destination.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 { Ok(()) } else { Err(result) }
}

enum PrivacyPolicyTarget {
    Local(PathBuf),
    GitHub,
}

fn privacy_policy_target(executable: &Path) -> PrivacyPolicyTarget {
    let local = executable
        .parent()
        .map(|directory| directory.join("privacy.txt"))
        .filter(|path| path.is_file());
    local.map_or(PrivacyPolicyTarget::GitHub, PrivacyPolicyTarget::Local)
}

fn license_target(executable: &Path) -> PathBuf {
    executable
        .parent()
        .map(|directory| directory.join("license.txt"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("LICENSE"))
}

fn valid_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && !tag.contains('/')
        && !tag.contains('?')
        && !tag.contains('#')
        && tag
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '+' | 'v'))
        && parse_tag_semver(tag).is_some()
}

fn parse_tag_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let value = tag.strip_prefix('v').unwrap_or(tag);
    if value.contains('+') {
        return None;
    }
    let value = value.split('-').next().unwrap_or(value);
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::PRIVACY_POLICY_URL;
    use super::{PrivacyPolicyTarget, license_target, privacy_policy_target};
    use std::{fs, path::PathBuf};

    // Positive tests
    #[test]
    fn privacy_policy_prefers_the_document_beside_the_executable() {
        let root =
            std::env::temp_dir().join(format!("hardware-info-policy-{}", std::process::id()));
        fs::create_dir(&root).expect("create isolated policy fixture");
        fs::write(root.join("privacy.txt"), "Privacy policy").expect("write policy fixture");
        let executable = root.join("Hardware Info.exe");

        assert!(matches!(
            privacy_policy_target(&executable),
            PrivacyPolicyTarget::Local(path) if path == root.join("privacy.txt")
        ));
        fs::remove_file(root.join("privacy.txt")).expect("remove policy fixture");
        fs::remove_dir(root).expect("remove fixture directory");
    }

    // Negative tests
    #[test]
    fn privacy_policy_falls_back_when_the_packaged_document_is_missing() {
        let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("privacy-policy-test")
            .join("Hardware Info.exe");

        assert!(matches!(
            privacy_policy_target(&executable),
            PrivacyPolicyTarget::GitHub
        ));
        assert_eq!(
            PRIVACY_POLICY_URL,
            format!(
                "https://github.com/simonkurtz-MSFT/hardware-info/blob/v{}/docs/privacy.md",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    // Positive tests
    #[test]
    fn license_prefers_the_plain_text_copy_beside_the_executable() {
        let root =
            std::env::temp_dir().join(format!("hardware-info-license-{}", std::process::id()));
        fs::create_dir(&root).expect("create isolated license fixture");
        fs::write(root.join("license.txt"), "MIT License").expect("write license fixture");
        let executable = root.join("Hardware Info.exe");

        assert_eq!(license_target(&executable), root.join("license.txt"));
        fs::remove_file(root.join("license.txt")).expect("remove license fixture");
        fs::remove_dir(root).expect("remove fixture directory");
    }

    // Negative tests
    #[test]
    fn license_uses_the_checked_in_text_when_the_packaged_copy_is_missing() {
        let root = std::env::temp_dir().join(format!(
            "hardware-info-license-missing-{}",
            std::process::id()
        ));
        fs::create_dir(&root).expect("create isolated license fixture");
        let executable = root.join("Hardware Info.exe");

        assert_eq!(
            license_target(&executable),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("LICENSE")
        );
        fs::remove_dir(root).expect("remove fixture directory");
    }
}
