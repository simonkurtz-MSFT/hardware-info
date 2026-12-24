use super::*;

#[derive(Default)]
struct Fixture {
    calls: Vec<(String, Vec<OsString>, bool)>,
    fail: Option<String>,
    targets: Option<String>,
}

impl Runner for Fixture {
    fn invoke(
        &mut self,
        program: &str,
        args: &[OsString],
        _capture: bool,
        rustdoc: bool,
    ) -> Result<String, Failure> {
        self.calls.push((program.into(), args.into(), rustdoc));
        if self.fail.as_deref() == args.first().and_then(|v| v.to_str()) {
            return Err(Failure {
                message: "fixture failure".into(),
                code: 23,
            });
        }
        Ok(match (program, args.first().and_then(|v| v.to_str())) {
            ("rustc", _) => format!("host: {X64}\n"),
            ("rustup", Some("target")) => self
                .targets
                .clone()
                .unwrap_or_else(|| format!("{X64}\n{ARM64}\n")),
            ("rustup", Some("component")) => "clippy-test\nrustfmt-test\n".into(),
            _ => String::new(),
        })
    }
}

fn options(args: &[&str], windows: bool) -> Options {
    parse(&words(args), windows).expect("valid fixture")
}

// Positive tests: fake runners cannot read hardware or install tools.
#[test]
fn validation_runs_locked_native_and_store_gates() {
    let mut runner = Fixture::default();
    execute(
        &options(&["validate", "--offline"], true),
        true,
        "1.91.0",
        &[],
        &mut runner,
    )
    .unwrap();
    let calls: Vec<_> = runner
        .calls
        .iter()
        .filter(|call| call.0 == "cargo")
        .collect();
    assert_eq!(
        calls
            .iter()
            .map(|call| call.1[0].to_str().unwrap())
            .collect::<Vec<_>>(),
        ["fmt", "clippy", "clippy", "doc", "test", "test"]
    );
    for call in &calls[1..] {
        assert!(call.1.contains(&"--locked".into()));
        assert!(call.1.windows(2).any(|pair| pair == ["--target", X64]));
    }
    assert!(calls[2].1.contains(&"microsoft-store".into()));
    assert!(calls[5].1.contains(&"microsoft-store".into()));
    assert!(calls[3].2);
}

#[test]
fn linux_limits_build_lint_and_tests_to_the_portable_library() {
    for action in ["build", "release", "lint", "test", "doc"] {
        let mut runner = Fixture::default();
        execute(
            &options(&[action], false),
            false,
            "1.91.0",
            &[],
            &mut runner,
        )
        .unwrap();
        let call = runner.calls.last().unwrap();
        assert!(call.1.contains(&"--lib".into()));
    }
}

#[test]
fn cross_build_sets_target_and_forwards_application_arguments() {
    let mut runner = Fixture::default();
    execute(
        &options(&["release", "--target", "arm64"], true),
        true,
        "1.91.0",
        &[],
        &mut runner,
    )
    .unwrap();
    assert!(
        runner
            .calls
            .last()
            .unwrap()
            .1
            .windows(2)
            .any(|v| v == ["--target", ARM64])
    );
    let args = [
        "run-cli",
        "--offline",
        "--",
        "a b",
        "",
        ";not-a-shell",
        "--target",
    ];
    let mut runner = Fixture::default();
    execute(&options(&args, true), true, "1.91.0", &[], &mut runner).unwrap();
    let call = &runner.calls.last().unwrap().1;
    let separator = call.iter().position(|v| v == "--").unwrap();
    assert_eq!(&call[separator + 1..], &words(&args[3..]));
}

// Negative tests: invalid options fail before any process is launched.
#[test]
fn invalid_options_and_unsupported_platforms_fail() {
    for args in [
        vec!["unknown"],
        vec!["build", "--target"],
        vec!["build", "--target", "bad"],
        vec!["build", "--offline", "--offline"],
        vec!["validate", "--target", "x64"],
        vec!["test", "--", "x"],
        vec!["packages", "--offline"],
    ] {
        assert!(parse(&words(&args), true).is_err(), "{args:?}");
    }
    assert!(parse(&words(&["run"]), false).is_err());
    assert!(parse(&words(&["build", "--target", "arm64"]), false).is_err());
}

#[test]
fn cross_test_and_missing_target_fail_before_cargo() {
    let mut runner = Fixture::default();
    assert!(
        execute(
            &options(&["test", "--target", "arm64"], true),
            true,
            "1.91.0",
            &[],
            &mut runner
        )
        .is_err()
    );
    assert!(!runner.calls.iter().any(|call| call.0 == "cargo"));
    let mut runner = Fixture {
        targets: Some(String::new()),
        ..Fixture::default()
    };
    let error = execute(&options(&["build"], true), true, "1.91.0", &[], &mut runner).unwrap_err();
    assert!(error.message.contains("Missing Rust target"));
}

#[test]
fn validation_stops_and_propagates_first_failure() {
    let mut runner = Fixture {
        fail: Some("clippy".into()),
        ..Fixture::default()
    };
    let error = execute(
        &options(&["validate"], true),
        true,
        "1.91.0",
        &[],
        &mut runner,
    )
    .unwrap_err();
    assert_eq!(error.code, 23);
    assert!(
        !runner
            .calls
            .iter()
            .any(|call| call.1.first().is_some_and(|arg| arg == "test"))
    );
}

#[test]
fn missing_program_is_reported_without_installing_it() {
    let mut runner = ProcessRunner {
        root: env::temp_dir(),
        channel: "1.91.0".into(),
        offline: true,
    };
    let error = runner
        .invoke("hardware-info-missing-test-program", &[], false, false)
        .unwrap_err();
    assert!(error.message.contains("check PATH"));
}

#[test]
fn package_checks_include_each_locked_registry_dependency() {
    let lock = r#"
[[package]]
name = "local"
version = "1.0"
[[package]]
name = "a"
version = "1.2"
source = "registry+https://github.com/rust-lang/crates.io-index"
[[package]]
name = "b"
version = "2.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
    let packages = locked_packages(lock).unwrap();
    assert_eq!(
        packages,
        [("a".into(), "1.2".into()), ("b".into(), "2.0".into())]
    );
    let mut runner = Fixture::default();
    execute(
        &options(&["packages"], true),
        true,
        "1.91.0",
        &packages,
        &mut runner,
    )
    .unwrap();
    assert_eq!(runner.calls.len(), 2);
    assert_eq!(runner.calls[0].1[1], "a");
    assert_eq!(runner.calls[1].1[1], "b");
    assert!(
        locked_packages("[[package]]\nname = \"x\"\nsource = \"git+https://example.test/x\"")
            .is_err()
    );
    assert!(locked_packages("[[package]]\nname = \"-\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"").is_err());
}

#[test]
fn release_packaging_does_not_include_developer_tooling() {
    let zip = include_str!("../../.github/scripts/package-release.ps1");
    let copies: Vec<_> = zip
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.starts_with("Copy-Item ")
                || line.starts_with("node .github\\scripts\\privacy-text.cjs ")
        })
        .collect();
    assert_eq!(
        copies,
        [
            "Copy-Item (Join-Path $build 'hardware-info.exe') (Join-Path $stage 'Hardware Info.exe')",
            "Copy-Item (Join-Path $build 'hardware-info-cli.exe') (Join-Path $stage 'Hardware Info CLI.exe')",
            "Copy-Item LICENSE, README.md $stage",
            "Copy-Item LICENSE (Join-Path $stage 'license.txt')",
            "node .github\\scripts\\privacy-text.cjs docs\\privacy.md (Join-Path $stage 'privacy.txt')",
        ]
    );
    let msix = include_str!("../../.github/scripts/package-msix.ps1");
    let copies: Vec<_> = msix
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("Copy-Item "))
        .collect();
    assert_eq!(
        copies,
        [
            "Copy-Item -LiteralPath $Executable -Destination (Join-Path $stage 'Hardware Info.exe')",
            "Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\\..\\LICENSE') -Destination (Join-Path $stage 'license.txt')",
        ]
    );
}
