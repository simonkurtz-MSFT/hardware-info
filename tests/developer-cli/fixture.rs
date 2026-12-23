//! Harmless subprocess fixture for the Windows job-object regression test.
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
