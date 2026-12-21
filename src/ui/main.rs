//! Window front end. Double-click to run; use `hardware-info-cli` for a terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![deny(unsafe_code)]
// Off Windows only the stub `main` runs, so the portable modules (built so their
// unit tests still run) would otherwise warn about being unused.
#![cfg_attr(not(windows), allow(dead_code))]

mod display;
mod dxcore;
mod glyph;
mod icon;
#[cfg(test)]
mod icon_file;
mod menu;
mod placement;
mod settings;
mod usage;
mod view;

#[cfg(windows)]
mod elevation;
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
mod github_links;
#[cfg(windows)]
mod handoff;
#[cfg(windows)]
mod menu_window;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod release_check;
#[cfg(windows)]
mod settings_store;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod window;

fn main() {
    #[cfg(windows)]
    {
        let code = window::run();
        std::process::exit(code);
    }
    #[cfg(not(windows))]
    {
        eprintln!("hardware-info supports Windows 11 only.");
        std::process::exit(1);
    }
}
