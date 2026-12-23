//! Pure display inventory formatting and interpretation.

use hardware_info::number_format::NumberFormat;
use hardware_info::report::Row;

/// One active display path. Labels contain only a sanitized Windows display
/// source name and a local ordinal, never a monitor device path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub label: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub resolution: Option<(u32, u32)>,
    pub refresh_rate: Option<(u32, u32)>,
    pub orientation: Option<Orientation>,
    pub connection: Option<&'static str>,
}

/// Rotation of the active display path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Landscape,
    Portrait,
    LandscapeFlipped,
    PortraitFlipped,
}

impl Orientation {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Landscape => "Landscape",
            Self::Portrait => "Portrait",
            Self::LandscapeFlipped => "Landscape (flipped)",
            Self::PortraitFlipped => "Portrait (flipped)",
        }
    }
}

/// The latest local display query. A Windows error is retained rather than
/// presenting an inaccessible configuration as an empty display list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    pub displays: Vec<Display>,
    pub error: Option<u32>,
}

impl Inventory {
    pub fn available(displays: Vec<Display>) -> Self {
        Self {
            displays,
            error: None,
        }
    }

    pub fn unavailable(error: u32) -> Self {
        Self {
            displays: Vec::new(),
            error: Some(error),
        }
    }

    pub fn rows(&self, numbers: &NumberFormat) -> Vec<Row> {
        if let Some(error) = self.error {
            return vec![Row::missing(
                "Active displays",
                &format!("Unavailable (Windows error {error})"),
            )];
        }

        let mut rows = vec![Row::found(
            "Active displays",
            numbers.integer(self.displays.len() as u64),
        )];
        if self.displays.is_empty() {
            rows.push(Row::missing("", "No active displays"));
            return rows;
        }

        for display in &self.displays {
            rows.push(Row::found("", &display.label));
            rows.push(match display.manufacturer.as_deref() {
                Some(manufacturer) => Row::found("Manufacturer", manufacturer),
                None => Row::missing("Manufacturer", "unavailable"),
            });
            rows.push(match display.model.as_deref() {
                Some(model) => Row::found("Model", model),
                None => Row::missing("Model", "unavailable"),
            });
            match display.resolution {
                Some((width, height)) if width > 0 && height > 0 => rows.push(Row::found(
                    "Resolution",
                    format!(
                        "{} x {}",
                        numbers.integer(width as u64),
                        numbers.integer(height as u64)
                    ),
                )),
                _ => rows.push(Row::missing("Resolution", "unavailable")),
            }
            match display.refresh_rate {
                Some((numerator, denominator)) if numerator > 0 && denominator > 0 => {
                    rows.push(Row::found(
                        "Refresh rate",
                        format!(
                            "{} Hz",
                            numbers.fixed(f64::from(numerator) / f64::from(denominator), 1)
                        ),
                    ))
                }
                _ => rows.push(Row::missing("Refresh rate", "unavailable")),
            }
            rows.push(match display.orientation {
                Some(orientation) => Row::found("Orientation", orientation.name()),
                None => Row::missing("Orientation", "unavailable"),
            });
            rows.push(match display.connection {
                Some(connection) => Row::found("Connection", connection),
                None => Row::missing("Connection", "unavailable"),
            });
        }
        rows
    }
}

/// Produces a numbered label from a Windows GDI source name without exposing
/// arbitrary API text. Only the conventional `\\.\DISPLAY<n>` suffix is
/// retained; invalid or missing names use the local ordinal alone.
pub fn source_label(ordinal: usize, source_name: Option<&[u16]>) -> String {
    let safe_suffix = source_name.and_then(|units| {
        let end = units
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
            .strip_prefix(r"\\.\DISPLAY")
            .filter(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()))
            .map(str::to_owned)
    });
    match safe_suffix {
        Some(suffix) => format!("Display {ordinal} (DISPLAY{suffix})"),
        None => format!("Display {ordinal}"),
    }
}

/// Decodes the three-letter PNP manufacturer code stored in an EDID header.
/// Zero is an absent/unrecognized code, not a manufacturer guess.
pub fn manufacturer(edid_manufacture_id: u16) -> Option<String> {
    if edid_manufacture_id == 0 {
        return None;
    }
    let chars = [
        (((edid_manufacture_id >> 10) & 0x1f) as u8).wrapping_add(b'@'),
        (((edid_manufacture_id >> 5) & 0x1f) as u8).wrapping_add(b'@'),
        ((edid_manufacture_id & 0x1f) as u8).wrapping_add(b'@'),
    ];
    chars
        .iter()
        .all(|&byte| byte.is_ascii_uppercase())
        .then(|| String::from_utf8(chars.to_vec()).ok())
        .flatten()
}

/// Converts the Windows display-configuration rotation value to a user-facing
/// orientation; unrecognized values remain unavailable.
pub fn orientation(rotation: i32) -> Option<Orientation> {
    match rotation {
        1 => Some(Orientation::Landscape),
        2 => Some(Orientation::Portrait),
        3 => Some(Orientation::LandscapeFlipped),
        4 => Some(Orientation::PortraitFlipped),
        _ => None,
    }
}

/// Converts the Windows output-technology value to a connection description.
pub fn connection(technology: i32) -> Option<&'static str> {
    match technology {
        0 => Some("VGA"),
        1 => Some("S-Video"),
        2 => Some("Composite"),
        3 => Some("Component"),
        4 => Some("DVI"),
        5 => Some("HDMI"),
        6 => Some("LVDS"),
        8 => Some("D-JPN"),
        9 => Some("SDI"),
        10 => Some("DisplayPort"),
        11 => Some("Embedded DisplayPort"),
        12 => Some("UDI external"),
        13 => Some("UDI embedded"),
        14 => Some("TV dongle"),
        15 => Some("Miracast"),
        16 => Some("Indirect wired"),
        17 => Some("Indirect virtual"),
        18 => Some("DisplayPort over USB"),
        i32::MIN => Some("Internal"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/display.rs"]
mod tests;
