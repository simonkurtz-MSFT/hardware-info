//! Contributor-only command dispatcher, compiled explicitly by the entrypoints.
//! It is not a Cargo target and is never part of either distributed application.
#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const X64: &str = "x86_64-pc-windows-msvc";
const ARM64: &str = "aarch64-pc-windows-msvc";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    action: String,
    target: String,
    offline: bool,
    app_args: Vec<OsString>,
}

fn parse(args: &[OsString], windows: bool) -> Result<Options, String> {
    let action = args
        .first()
        .and_then(|v| v.to_str())
        .ok_or("Missing or non-Unicode command.")?;
    let commands = [
        "check",
        "restore",
        "packages",
        "format-check",
        "format",
        "lint",
        "test",
        "build",
        "release",
        "doc",
        "validate",
        "run",
        "run-cli",
    ];
    if !commands.contains(&action) {
        return Err(format!("Unknown command: {action}. Use help for usage."));
    }
    let mut options = Options {
        action: action.to_owned(),
        target: "native".to_owned(),
        offline: false,
        app_args: Vec::new(),
    };
    let (mut index, mut seen_target) = (1, false);
    while index < args.len() {
        match args[index].to_str() {
            Some("--") if ["run", "run-cli"].contains(&action) => {
                options.app_args = args[index + 1..].to_vec();
                break;
            }
            Some("--offline") if !options.offline => options.offline = true,
            Some("--target") if !seen_target => {
                index += 1;
                let value = args.get(index).and_then(|v| v.to_str()).unwrap_or("");
                if !["native", "x64", "arm64"].contains(&value) {
                    return Err("--target requires native, x64 or arm64.".into());
                }
                options.target = value.into();
                seen_target = true;
            }
            _ => return Err(format!("Invalid or repeated option: {:?}.", args[index])),
        }
        index += 1;
    }
    if seen_target
        && ![
            "check", "restore", "lint", "test", "build", "release", "doc", "run", "run-cli",
        ]
        .contains(&action)
    {
        return Err(format!("{action} does not accept --target."));
    }
    if options.offline
        && ![
            "check", "restore", "lint", "test", "build", "release", "doc", "validate", "run",
            "run-cli",
        ]
        .contains(&action)
    {
        return Err(format!("{action} does not accept --offline."));
    }
    if !windows && options.target != "native" {
        return Err("Windows MSVC targets require Windows and matching MSVC tools.".into());
    }
    if !windows && ["run", "run-cli"].contains(&action) {
        return Err("Application launches require Windows.".into());
    }
    Ok(options)
}

#[derive(Debug)]
struct Failure {
    message: String,
    code: u8,
}

impl Failure {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 1,
        }
    }
}

trait Runner {
    fn invoke(
        &mut self,
        program: &str,
        args: &[OsString],
        capture: bool,
        rustdoc: bool,
    ) -> Result<String, Failure>;
}

struct ProcessRunner {
    root: PathBuf,
    channel: String,
    offline: bool,
}

impl Runner for ProcessRunner {
    fn invoke(
        &mut self,
        program: &str,
        args: &[OsString],
        capture: bool,
        rustdoc: bool,
    ) -> Result<String, Failure> {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&self.root)
            .env("RUSTUP_TOOLCHAIN", &self.channel)
            .env("RUSTUP_AUTO_INSTALL", "0");
        if self.offline {
            command.env("CARGO_NET_OFFLINE", "true");
        }
        if rustdoc {
            let mut flags = env::var_os("RUSTDOCFLAGS").unwrap_or_default();
            flags.push(" -D warnings");
            command.env("RUSTDOCFLAGS", flags);
        }
        let (status, stdout) = if capture {
            let output = command
                .output()
                .map_err(|e| Failure::new(format!("Cannot run {program}: {e}; check PATH.")))?;
            if !output.status.success() && !output.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&output.stderr));
            }
            (
                output.status,
                String::from_utf8_lossy(&output.stdout).into(),
            )
        } else {
            let status = command
                .status()
                .map_err(|e| Failure::new(format!("Cannot run {program}: {e}; check PATH.")))?;
            (status, String::new())
        };
        if !status.success() {
            return Err(Failure {
                message: format!("{program} failed ({status})."),
                code: status
                    .code()
                    .and_then(|n| u8::try_from(n).ok())
                    .filter(|n| *n != 0)
                    .unwrap_or(1),
            });
        }
        Ok(stdout)
    }
}

fn words(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn execute<R: Runner>(
    opts: &Options,
    windows: bool,
    channel: &str,
    packages: &[(String, String)],
    runner: &mut R,
) -> Result<(), Failure> {
    let action = opts.action.as_str();
    let needs_target = [
        "check", "restore", "lint", "test", "build", "release", "doc", "validate", "run", "run-cli",
    ]
    .contains(&action);
    let mut selected = String::new();
    if needs_target {
        let version = runner.invoke("rustc", &words(&["-vV"]), true, false)?;
        let host = version
            .lines()
            .find_map(|line| line.strip_prefix("host: "))
            .ok_or_else(|| Failure::new("rustc did not report a host target."))?;
        if windows && ![X64, ARM64].contains(&host) {
            return Err(Failure::new("Install an x64 or ARM64 MSVC Rust host."));
        }
        selected = match opts.target.as_str() {
            "x64" => X64,
            "arm64" => ARM64,
            _ => host,
        }
        .into();
        if ["test", "run", "run-cli"].contains(&action) && selected != host {
            return Err(Failure::new(format!(
                "Cannot test or launch {selected} on {host}; cross-build or lint instead."
            )));
        }
        let installed = runner.invoke(
            "rustup",
            &words(&["target", "list", "--installed", "--toolchain", channel]),
            true,
            false,
        )?;
        if !installed.lines().any(|line| line.trim() == selected) {
            return Err(Failure::new(format!(
                "Missing Rust target {selected}. Run setup --target {}.",
                opts.target
            )));
        }
        if action == "check" {
            println!("Rust host: {host}; selected target: {selected}; toolchain: {channel}");
        }
    }
    let target = || words(&["--target", &selected]);
    let cargo = |runner: &mut R, args: Vec<OsString>, doc: bool| {
        runner.invoke("cargo", &args, false, doc).map(|_| ())
    };
    let lint = |runner: &mut R, store: bool| {
        let mut args = words(&["clippy", "--locked"]);
        args.extend(words(&[if windows { "--all-targets" } else { "--lib" }]));
        args.extend(target());
        if store {
            args.extend(words(&["--features", "microsoft-store"]));
        }
        args.extend(words(&["--", "-D", "warnings"]));
        cargo(runner, args, false)
    };
    let tests = |runner: &mut R, store: bool| {
        let mut args = words(&["test", "--locked"]);
        args.extend(target());
        if !windows {
            args.push("--lib".into());
        }
        if store {
            args.extend(words(&["--features", "microsoft-store"]));
        }
        cargo(runner, args, false)
    };
    let docs = |runner: &mut R| {
        let mut args = words(&["doc", "--locked", "--no-deps"]);
        args.extend(target());
        if !windows {
            args.push("--lib".into());
        }
        cargo(runner, args, true)
    };
    match action {
        "check" => {
            runner.invoke("cargo", &words(&["--version"]), false, false)?;
            let components = runner.invoke(
                "rustup",
                &words(&["component", "list", "--installed", "--toolchain", channel]),
                true,
                false,
            )?;
            print!("{components}");
            for component in ["clippy-", "rustfmt-"] {
                if !components.lines().any(|line| line.starts_with(component)) {
                    return Err(Failure::new(format!("Missing {component}; rerun setup.")));
                }
            }
            if windows {
                println!(r"Need MSVC and the Windows SDK? Run .\start.ps1 install-build-tools.");
            } else {
                println!("Need a compiler and linker? Run bash start.sh install-build-tools.");
            }
        }
        "restore" => {
            let mut args = words(&["fetch", "--locked"]);
            args.extend(target());
            cargo(runner, args, false)?;
        }
        "packages" => {
            println!("Querying crates.io; no manifests or lockfiles are changed.");
            for (name, version) in packages {
                println!("Locked {name}: {version}");
                cargo(
                    runner,
                    words(&["search", name, "--limit", "1", "--registry", "crates-io"]),
                    false,
                )?;
            }
        }
        "format-check" | "format" => {
            let check = action == "format-check";
            let mut args = words(&["fmt", "--all"]);
            if check {
                args.extend(words(&["--", "--check"]));
            }
            cargo(runner, args, false)?;
            let mut args = words(&["--edition", "2024"]);
            if check {
                args.push("--check".into());
            }
            args.extend(words(&[
                "scripts/dev.rs",
                "tests/developer-cli/dispatch.rs",
                "tests/developer-cli/fixture.rs",
            ]));
            runner.invoke("rustfmt", &args, false, false)?;
        }
        "lint" => lint(runner, false)?,
        "test" => tests(runner, false)?,
        "doc" => docs(runner)?,
        "build" | "release" => {
            let mut args = words(&["build", "--locked"]);
            if action == "release" {
                args.push("--release".into());
            }
            args.extend(target());
            if !windows {
                args.push("--lib".into());
            }
            cargo(runner, args, false)?;
        }
        "validate" => {
            cargo(runner, words(&["fmt", "--all", "--", "--check"]), false)?;
            runner.invoke(
                "rustfmt",
                &words(&[
                    "--edition",
                    "2024",
                    "--check",
                    "scripts/dev.rs",
                    "tests/developer-cli/dispatch.rs",
                    "tests/developer-cli/fixture.rs",
                ]),
                false,
                false,
            )?;
            lint(runner, false)?;
            if windows {
                lint(runner, true)?;
            }
            docs(runner)?;
            tests(runner, false)?;
            if windows {
                tests(runner, true)?;
            }
        }
        "run" | "run-cli" => {
            let mut args = words(&["run", "--locked"]);
            args.extend(target());
            args.extend(words(&[
                "--bin",
                if action == "run" {
                    "hardware-info"
                } else {
                    "hardware-info-cli"
                },
                "--",
            ]));
            args.extend(opts.app_args.clone());
            cargo(runner, args, false)?;
        }
        _ => return Err(Failure::new("Unsupported command.")),
    }
    Ok(())
}

fn channel(root: &Path) -> Result<String, Failure> {
    let contents = fs::read_to_string(root.join("rust-toolchain.toml"))
        .map_err(|e| Failure::new(format!("Cannot read rust-toolchain.toml: {e}")))?;
    contents
        .lines()
        .find_map(|line| line.strip_prefix("channel = \"")?.strip_suffix('"'))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Failure::new("Missing Rust channel in rust-toolchain.toml."))
}

fn locked_packages(text: &str) -> Result<Vec<(String, String)>, Failure> {
    let mut packages = Vec::new();
    for block in text.split("[[package]]").skip(1) {
        let field = |key: &str| {
            block.lines().find_map(|line| {
                line.strip_prefix(key)
                    .and_then(|value| value.strip_prefix(" = \""))
                    .and_then(|value| value.strip_suffix('"'))
            })
        };
        if let Some(source) = field("source") {
            if source != "registry+https://github.com/rust-lang/crates.io-index" {
                return Err(Failure::new(format!(
                    "Unsupported dependency source {source}; inspect it separately."
                )));
            }
            let name =
                field("name").ok_or_else(|| Failure::new("Lockfile package missing name."))?;
            let version = field("version")
                .ok_or_else(|| Failure::new("Lockfile package missing version."))?;
            if name.is_empty()
                || !name.as_bytes()[0].is_ascii_alphanumeric()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(Failure::new(
                    "Lockfile contains an invalid registry package name.",
                ));
            }
            packages.push((name.into(), version.into()));
        }
    }
    if packages.is_empty() {
        return Err(Failure::new("No crates.io packages found in Cargo.lock."));
    }
    Ok(packages)
}

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let Some(root) = arguments.next() else {
        eprintln!("Use start.ps1 or start.sh.");
        return ExitCode::from(2);
    };
    let args: Vec<_> = arguments.collect();
    let opts = match parse(&args, cfg!(windows)) {
        Ok(value) => value,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let root = PathBuf::from(root);
    let channel = match channel(&root) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{}", error.message);
            return ExitCode::from(error.code);
        }
    };
    let packages = if opts.action == "packages" {
        match fs::read_to_string(root.join("Cargo.lock"))
            .map_err(|e| Failure::new(format!("Cannot read Cargo.lock: {e}")))
            .and_then(|text| locked_packages(&text))
        {
            Ok(packages) => packages,
            Err(error) => {
                eprintln!("{}", error.message);
                return ExitCode::from(error.code);
            }
        }
    } else {
        Vec::new()
    };
    let mut runner = ProcessRunner {
        root,
        channel: channel.clone(),
        offline: opts.offline,
    };
    match execute(&opts, cfg!(windows), &channel, &packages, &mut runner) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", error.message);
            ExitCode::from(error.code)
        }
    }
}

#[cfg(test)]
#[path = "../tests/developer-cli/dispatch.rs"]
mod tests;
