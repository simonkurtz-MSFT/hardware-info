//! Hardware Info: a private, offline temperature and fan monitor.
//!
//! This library holds what the window (`src/ui`) and the terminal tool
//! (`src/cli`) share: reading the sensors and describing what was read. The
//! front ends depend on it and never on each other.
//!
//! The crate reads local sensors only and performs no network or update
//! requests. It has no telemetry, and `tests/privacy.rs` guards that property.

#![deny(unsafe_code)]

#[cfg(windows)]
pub mod battery;
pub mod device;
pub mod fan;
pub mod hardware;
pub mod model;
pub mod network;
pub mod number_format;
#[cfg(windows)]
pub mod optical;
pub mod report;
pub mod smbios;
pub mod system;
pub mod temperature;
pub mod topology;

#[cfg(windows)]
pub mod live;

#[cfg(windows)]
pub mod sampler;

#[cfg(windows)]
pub mod storage;

#[cfg(any(windows, test))]
mod surface_fan;

#[cfg(windows)]
pub mod win;

/// Version of this build, from the package manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
