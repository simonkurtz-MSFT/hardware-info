//! Window front end. Double-click to run; use `hardware-info-cli` for a terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    {
        let code = hardware_info::ui::run();
        std::process::exit(code);
    }
    #[cfg(not(windows))]
    {
        eprintln!("hardware-info supports Windows 11 only.");
        std::process::exit(1);
    }
}
