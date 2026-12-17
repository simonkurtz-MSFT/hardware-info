//! Hardware Info: a private, offline temperature and fan monitor.
//!
//! The crate reads local sensors only. It has no networking code, no update
//! check and no telemetry, and `tests/privacy.rs` guards that property.

#![deny(unsafe_code)]

pub mod device;
pub mod fan;
pub mod model;
pub mod report;
pub mod settings;
pub mod system;
pub mod temperature;
pub mod usage;
pub mod view;

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub mod process;

#[cfg(windows)]
pub mod sampler;

#[cfg(windows)]
pub mod settings_store;

#[cfg(windows)]
pub mod ui;

/// Version of this build, from the package manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
