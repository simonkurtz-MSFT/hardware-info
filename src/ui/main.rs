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
mod status_bar;
mod temperature_tracking;
mod usage;
mod view;

#[cfg(all(windows, not(feature = "microsoft-store")))]
mod elevation;
#[cfg(all(windows, feature = "microsoft-store"))]
mod elevation {
    use crate::handoff::HandoffError;

    pub struct UserProfile;

    impl UserProfile {
        pub fn interactive() -> Option<Self> {
            Some(Self)
        }

        pub fn current() -> Option<Self> {
            Some(Self)
        }

        pub fn impersonation_handle(&self) -> usize {
            0
        }

        pub fn duplicate(&self) -> Option<Self> {
            Some(Self)
        }

        #[cfg(all(test, not(feature = "microsoft-store")))]
        pub fn is_elevated(&self) -> Option<bool> {
            Some(false)
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct ChildProcess;

    impl ChildProcess {
        pub fn process_id(&self) -> u32 {
            if cfg!(test) { std::process::id() } else { 0 }
        }

        pub fn is_running(&self) -> Result<bool, u32> {
            if cfg!(test) { Ok(true) } else { Err(50) }
        }

        pub fn is_own_executable(&self) -> bool {
            cfg!(test)
        }

        pub fn is_elevated(&self) -> Option<bool> {
            if cfg!(test) { Some(false) } else { None }
        }
    }

    impl crate::handoff::ChildCleanup for ChildProcess {
        fn wait_for_exit(&self, timeout_ms: u32) -> Result<bool, u32> {
            let _ = timeout_ms;
            self.is_running().map(|running| !running)
        }

        fn is_own_executable(&self) -> bool {
            ChildProcess::is_own_executable(self)
        }

        fn terminate(&self) -> Result<(), u32> {
            Err(50)
        }
    }

    pub fn start_elevated(_owner: usize, _arguments: &str) -> Result<ChildProcess, u32> {
        Err(50)
    }

    pub fn start_standard_user(
        _profile: &UserProfile,
        _arguments: &str,
    ) -> Result<ChildProcess, HandoffError> {
        crate::handoff::validate_standard_token(Some(false))?;
        Err(HandoffError::LaunchFailed(50))
    }

    #[cfg(all(test, not(feature = "microsoft-store")))]
    pub fn current_child_fixture() -> ChildProcess {
        ChildProcess
    }

    #[cfg(test)]
    include!("tests/elevation_store.rs");
}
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
mod sampling;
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
