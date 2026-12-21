//! Console front end: prints one report and exits.
#![deny(unsafe_code)]
// Off Windows only the stub `run` exists, so the renderers would otherwise warn
// about being unused.
#![cfg_attr(not(windows), allow(dead_code))]

mod render;

use std::process::ExitCode;

const USAGE: &str = "\
Usage: hardware-info-cli [--json]

Prints temperatures, fan speeds and hardware details once and exits.
Everything is read locally; nothing is sent anywhere.

Options:
  --json         Print a single-line JSON document instead of text
  -h, --help     Show this help
  -V, --version  Show the version";

fn main() -> ExitCode {
    let mut json = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("hardware-info-cli {}", hardware_info::VERSION);
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("Unknown option: {other}\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }

    run(json)
}

#[cfg(windows)]
fn run(json: bool) -> ExitCode {
    use hardware_info::{sampler::Sampler, system};

    let info = system::detect();
    let snapshot = Sampler::new().sample();
    let text = if json {
        render::render_json(&info, &snapshot, hardware_info::VERSION)
    } else {
        let numbers = match hardware_info::win::user_number_format() {
            Ok(numbers) => numbers,
            Err(error) => {
                eprintln!(
                    "Warning: regional number settings are unavailable (Windows error {error}); \
                     numbers will be displayed without grouping."
                );
                hardware_info::number_format::NumberFormat::invariant()
            }
        };
        render::render_text(&info, &snapshot, hardware_info::VERSION, &numbers)
    };
    println!("{}", text.trim_end());
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn run(_json: bool) -> ExitCode {
    eprintln!("hardware-info supports Windows 11 only.");
    ExitCode::FAILURE
}
