use super::*;
use hardware_info::number_format::NumberFormat;

fn display(label: &str) -> Display {
    Display {
        label: label.into(),
        manufacturer: Some("DEL".into()),
        model: Some("Dell Monitor".into()),
        resolution: Some((1920, 1080)),
        refresh_rate: Some((60000, 1001)),
        orientation: Some(Orientation::Landscape),
        connection: Some("HDMI"),
    }
}

// Positive tests
#[test]
fn inventory_formats_each_active_display_and_its_settings() {
    let inventory = Inventory::available(vec![display("Display 1"), display("Display 2")]);
    let rows = inventory.rows(&NumberFormat::invariant());

    assert_eq!(rows[0].label, "Active displays");
    assert_eq!(rows[0].value, "2");
    assert!(rows.iter().any(|row| row.value == "Display 1"));
    assert!(rows.iter().any(|row| row.value == "Display 2"));
    assert!(
        rows.iter()
            .any(|row| row.label == "Manufacturer" && row.value == "DEL")
    );
    assert!(
        rows.iter()
            .any(|row| row.label == "Model" && row.value == "Dell Monitor")
    );
    assert!(rows.iter().any(|row| row.value == "1920 x 1080"));
    assert!(rows.iter().any(|row| row.value == "59.9 Hz"));
    assert!(rows.iter().any(|row| row.value == "Landscape"));
    assert!(rows.iter().any(|row| row.value == "HDMI"));
}

#[test]
fn orientation_and_connection_values_are_named_only_when_supported() {
    assert_eq!(orientation(1), Some(Orientation::Landscape));
    assert_eq!(orientation(2), Some(Orientation::Portrait));
    assert_eq!(orientation(3), Some(Orientation::LandscapeFlipped));
    assert_eq!(orientation(4), Some(Orientation::PortraitFlipped));
    assert_eq!(orientation(0), None);
    assert_eq!(connection(10), Some("DisplayPort"));
    assert_eq!(connection(i32::MIN), Some("Internal"));
    assert_eq!(connection(99), None);
}

#[test]
fn source_labels_discard_arbitrary_device_names() {
    let valid: Vec<u16> = r"\\.\DISPLAY12".encode_utf16().chain([0]).collect();
    let arbitrary: Vec<u16> = r"\\?\DISPLAY#MONITOR#IDENTIFIER".encode_utf16().collect();
    assert_eq!(source_label(2, Some(&valid)), "Display 2 (DISPLAY12)");
    assert_eq!(source_label(2, Some(&arbitrary)), "Display 2");
    assert_eq!(source_label(2, None), "Display 2");
}

#[test]
fn edid_manufacturer_codes_decode_to_three_letter_names() {
    assert_eq!(manufacturer(0x0443), Some("ABC".into()));
    assert_eq!(manufacturer(0), None);
}

// Negative tests
#[test]
fn missing_fields_and_empty_inventory_are_not_guessed() {
    let inventory = Inventory::available(vec![Display {
        label: "Display 1".into(),
        manufacturer: None,
        model: None,
        resolution: None,
        refresh_rate: Some((60, 0)),
        orientation: None,
        connection: None,
    }]);
    let rows = inventory.rows(&NumberFormat::invariant());

    for label in [
        "Manufacturer",
        "Model",
        "Resolution",
        "Refresh rate",
        "Orientation",
        "Connection",
    ] {
        assert!(
            rows.iter()
                .any(|row| { row.label == label && row.value == "unavailable" && row.missing })
        );
    }
    let empty = Inventory::available(Vec::new()).rows(&NumberFormat::invariant());
    assert_eq!(empty[0].value, "0");
    assert!(empty.iter().any(|row| row.value == "No active displays"));
}

#[test]
fn failed_or_denied_query_is_distinguished_from_no_displays() {
    for error in [5, 50] {
        let rows = Inventory::unavailable(error).rows(&NumberFormat::invariant());
        assert_eq!(rows.len(), 1);
        assert!(rows[0].missing);
        assert_eq!(
            rows[0].value,
            format!("Unavailable (Windows error {error})")
        );
    }
}
