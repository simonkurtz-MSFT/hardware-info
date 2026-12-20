//! End-to-end checks of the console executable.

use std::process::Command;

const CLI: &str = env!("CARGO_BIN_EXE_hardware-info-cli");

fn run(args: &[&str]) -> std::process::Output {
    Command::new(CLI).args(args).output().expect("cli starts")
}

// Positive tests
#[test]
fn text_report_has_the_expected_sections() {
    let output = run(&[]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    for heading in [
        "Hardware Info",
        "Device:",
        "CPU:",
        "GPU:",
        "NPU:",
        "Architecture:",
        "Temperatures",
        "Fans",
        "Central Processing Unit (CPU)",
        "Memory",
    ] {
        assert!(text.contains(heading), "missing `{heading}` in:\n{text}");
    }
}

#[test]
fn json_report_is_a_single_object_with_all_sections() {
    let output = run(&["--json"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.trim();
    assert_eq!(line.lines().count(), 1, "expected one line of JSON");
    assert!(line.starts_with('{') && line.ends_with('}'));
    for key in [
        "\"version\"",
        "\"device\"",
        "\"cpu\"",
        "\"gpus\"",
        "\"npus\"",
        "\"processor\"",
        "\"memory\"",
        "\"mainboard\"",
        "\"temperatures\"",
        "\"fans\"",
        "\"warnings\"",
    ] {
        assert!(line.contains(key), "missing {key} in {line}");
    }
}

#[test]
fn reports_the_architecture_it_was_built_for() {
    let output = run(&["--json"]);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let expected = if cfg!(target_arch = "aarch64") {
        "ARM64"
    } else {
        "x64"
    };
    assert!(
        text.contains(&format!("\"buildArchitecture\":\"{expected}\"")),
        "{text}"
    );
}

#[test]
fn help_and_version_exit_successfully() {
    for flag in ["--help", "-h", "--version", "-V"] {
        assert!(run(&[flag]).status.success(), "{flag} should succeed");
    }
}

// Negative tests
#[test]
fn unknown_option_fails_with_usage_code() {
    let output = run(&["--bogus"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Unknown option"));
}
