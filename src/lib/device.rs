//! Device identity: make and model, and the names of display and neural
//! processing hardware. Pure logic only; the Windows readers live in
//! [`crate::system`].

/// Make and model of the machine, as the firmware reports them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// Product line. Some makers put the marketing model name here instead
    /// of in `model`.
    pub family: Option<String>,
    /// True when the manufacturer or model looks like an unfilled factory
    /// template rather than a real name.
    pub placeholder: bool,
}

/// Phrases that firmware leaves behind when a field was never filled in.
const PLACEHOLDER_PHRASES: [&str; 8] = [
    "to be filled",
    "default string",
    "system manufacturer",
    "system product name",
    "system version",
    "o.e.m",
    "not applicable",
    "product name",
];

/// Whole values that carry no information.
const EMPTY_VALUES: [&str; 6] = [
    "unknown",
    "none",
    "n/a",
    "default",
    "undefined",
    "not specified",
];

/// Trims `text`, collapses runs of whitespace and removes control characters.
/// Returns `None` when nothing is left.
pub fn clean_text(text: &str) -> Option<String> {
    let cleaned = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!cleaned.is_empty()).then_some(cleaned)
}

/// True when `text` looks like a template value instead of a real name.
pub fn looks_like_placeholder(text: &str) -> bool {
    let lower = text.to_lowercase();
    EMPTY_VALUES.contains(&lower.as_str()) || PLACEHOLDER_PHRASES.iter().any(|p| lower.contains(p))
}

fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

impl DeviceInfo {
    /// Builds a [`DeviceInfo`] from the raw firmware strings.
    pub fn from_firmware(
        manufacturer: Option<&str>,
        model: Option<&str>,
        family: Option<&str>,
    ) -> Self {
        let manufacturer = manufacturer.and_then(clean_text);
        let model = model.and_then(clean_text);
        let family = family.and_then(clean_text);
        let placeholder = [&manufacturer, &model]
            .into_iter()
            .flatten()
            .any(|value| looks_like_placeholder(value));
        let family = family.filter(|value| !looks_like_placeholder(value));
        Self {
            manufacturer,
            model,
            family,
            placeholder,
        }
    }

    /// One-line name such as `Contoso Laptop 7`, or `None` when the firmware
    /// reported neither a manufacturer nor a model.
    pub fn display_name(&self) -> Option<String> {
        let name = match (&self.manufacturer, &self.model) {
            (Some(make), Some(model)) if model.to_lowercase().starts_with(&make.to_lowercase()) => {
                model.clone()
            }
            (Some(make), Some(model)) => format!("{make} {model}"),
            (Some(only), None) | (None, Some(only)) => only.clone(),
            (None, None) => return None,
        };
        match &self.family {
            Some(family) if !self.placeholder && !contains_ignore_case(&name, family) => {
                Some(format!("{name} ({family})"))
            }
            _ => Some(name),
        }
    }
}

/// True for the virtual display adapter that Windows adds to remote desktop
/// sessions, which is not a GPU.
pub fn is_virtual_display(name: &str) -> bool {
    contains_ignore_case(name, "remote display adapter")
}

/// Cleans device names read from the system, dropping empty and virtual
/// entries. Keeps the original order.
pub fn clean_adapter_names<I, S>(names: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    names
        .into_iter()
        .filter_map(|name| clean_text(name.as_ref()))
        .filter(|name| !is_virtual_display(name))
        .collect()
}

#[cfg(test)]
#[path = "tests/device.rs"]
mod tests;
