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

impl FooterStatus {
    pub fn line(&self) -> String {
        format!(
            "{} | {} | {} | {}",
            self.version, self.update, self.privilege, self.usage
        )
    }
}

pub fn footer_status(
    version: Option<&str>,
    release: &ReleaseStatus,
    elevated: Option<bool>,
    process: Option<&ProcessUsage>,
    numbers: &NumberFormat,
) -> FooterStatus {
    let version = version.map_or_else(
        || "Version n/a".to_string(),
        |version| format!("v{version}"),
    );
    let (update, release_tag) = match release {
        ReleaseStatus::NeverChecked => ("Not checked".to_string(), None),
        ReleaseStatus::Checking => ("Checking...".to_string(), None),
        ReleaseStatus::Newer { tag, .. } => (format!("Update {tag}"), Some(tag.clone())),
        ReleaseStatus::UpToDate => ("Up to date".to_string(), None),
        ReleaseStatus::Failed(_) => ("Check unavailable".to_string(), None),
    };
    let privilege = match elevated {
        Some(true) => "Admin",
        Some(false) => "Standard",
        None => "Privilege n/a",
    }
    .to_string();
    let usage = match process {
        Some(process) => format!(
            "App CPU {}, RAM {}",
            format_process_cpu(process, numbers),
            format_megabytes(process.total_tenth_mb, numbers)
        ),
        None => "App CPU n/a, RAM n/a".to_string(),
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
