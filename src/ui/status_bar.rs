//! Text shown in the window's fixed footer, derived without platform calls.

use hardware_info::number_format::NumberFormat;

use crate::release_check::ReleaseStatus;
use crate::usage::{ProcessUsage, format_megabytes, format_process_cpu};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterStatus {
    pub version: String,
    pub update: String,
    pub privilege: String,
    pub usage: String,
    pub release_tag: Option<String>,
}

pub fn footer_status(
    version: Option<&str>,
    release: &ReleaseStatus,
    elevated: Option<bool>,
    process: Option<&ProcessUsage>,
    numbers: &NumberFormat,
) -> FooterStatus {
    let version = version.map_or_else(
        || "Hardware Info version unavailable".to_string(),
        |version| format!("Hardware Info v{version}"),
    );
    let (update, release_tag) = match release {
        ReleaseStatus::NeverChecked => ("Updates not checked".to_string(), None),
        ReleaseStatus::Checking => ("Checking for updates...".to_string(), None),
        ReleaseStatus::Newer { tag, .. } => (format!("Update available: {tag}"), Some(tag.clone())),
        ReleaseStatus::UpToDate => ("Up to date".to_string(), None),
        ReleaseStatus::Failed(_) => ("Update check unavailable".to_string(), None),
    };
    let privilege = match elevated {
        Some(true) => "Running as Administrator",
        Some(false) => "Running as Standard user",
        None => "Privilege state unavailable",
    }
    .to_string();
    let usage = match process {
        Some(process) => format!(
            "App CPU: {} | App working set: {}",
            format_process_cpu(process, numbers),
            format_megabytes(process.total_tenth_mb, numbers)
        ),
        None => "App CPU: unavailable | App working set: unavailable".to_string(),
    };

    FooterStatus {
        version,
        update,
        privilege,
        usage,
        release_tag,
    }
}

#[cfg(test)]
#[path = "tests/status_bar.rs"]
mod tests;
