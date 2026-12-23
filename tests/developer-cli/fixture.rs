//! Harmless subprocess fixture for the Windows launcher tests.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process::{Command, exit};
use std::thread;
use std::time::Duration;

fn main() {
    let args: Vec<_> = env::args_os().collect();
    match args.get(1).and_then(|arg| arg.to_str()) {
        Some("exit") => exit(23),
        Some("install") => {
            assert_eq!(
                args[2..8],
                [
                    "--id",
                    "Microsoft.VisualStudio.BuildTools",
                    "--exact",
                    "--source",
                    "winget",
                    "--override",
                ]
            );
            let config = env::var("DEV_TEST_VSCONFIG").expect("fixture config path");
            let expected = format!("--wait --passive --norestart --config \"{config}\"");
            assert_eq!(args[8], expected.as_str());
            assert_eq!(args.len(), 9);
            exit(23);
        }
        Some("-products") => {
            if !args.iter().any(|arg| arg == "-requires")
                || env::var_os("DEV_TEST_VS_READY").is_some()
            {
                println!(r"C:\Fixture Visual Studio");
            }
        }
        Some("tree") => {
            let directory = args.get(2).expect("fixture directory");
            let mut command = Command::new(env::current_exe().expect("fixture executable"));
            command.arg("child").arg(directory);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            let mut child = command.spawn().expect("fixture child");
            fs::write(
                std::path::Path::new(directory).join("parent.pid"),
                std::process::id().to_string(),
            )
            .expect("record fixture parent");
            let _ = child.wait();
        }
        Some("child") => {
            let directory = args.get(2).expect("fixture directory");
            fs::write(
                std::path::Path::new(directory).join("child.pid"),
                std::process::id().to_string(),
            )
            .expect("record fixture child");
            thread::sleep(Duration::from_secs(60));
        }
        _ => panic!("unknown fixture mode"),
    }
}
