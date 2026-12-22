//! Text shown in the window's fixed footer, derived without platform calls.

use hardware_info::number_format::NumberFormat;

use crate::release_check::ReleaseStatus;
use crate::usage::{ProcessUsage, format_megabytes, format_process_cpu};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterStatus {
    pub version: String,
    pub update: Option<String>,
    pub privilege: String,
    pub usage: String,
    pub release_tag: Option<String>,
}

impl FooterStatus {
    pub fn line(&self) -> String {
        let update = self
            .update
            .as_ref()
            .map_or_else(String::new, |update| format!(" | {update}"));
        format!(
            "{}{update} | {} | {}",
            self.version, self.privilege, self.usage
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
        ReleaseStatus::Newer { tag, .. } => (Some(format!("Update {tag}")), Some(tag.clone())),
        _ => (None, None),
    };
    let privilege = match elevated {
        Some(true) => "Admin",
        Some(false) => "Standard",
        None => "Privilege n/a",
    }
    .to_string();
    let usage = match process {
        Some(process) => format!(
            "App CPU {}, Private RAM {}",
            format_process_cpu(process, numbers),
            format_megabytes(process.private_tenth_mb, numbers)
        ),
        None => "App CPU n/a, Private RAM n/a".to_string(),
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
