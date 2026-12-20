use super::*;

// Positive tests
#[test]
fn board_reads_every_field_and_tidies_the_text() {
    let board = Board::from_firmware(|name| {
        Some(match name {
            "BaseBoardManufacturer" => "  Contoso \u{0}".into(),
            "BaseBoardProduct" => "Board  7".into(),
            "BaseBoardVersion" => "A1".into(),
            "BIOSVendor" => "Contoso Firmware".into(),
            "BIOSVersion" => "1.2.3".into(),
            "BIOSReleaseDate" => "01/02/2026".into(),
            _ => return None,
        })
    });
    assert_eq!(board.manufacturer.as_deref(), Some("Contoso"));
    assert_eq!(board.model.as_deref(), Some("Board 7"));
    assert_eq!(board.version.as_deref(), Some("A1"));
    assert_eq!(board.bios_vendor.as_deref(), Some("Contoso Firmware"));
    assert_eq!(board.bios_version.as_deref(), Some("1.2.3"));
    assert_eq!(board.bios_date.as_deref(), Some("01/02/2026"));
}

// Negative tests
#[test]
fn board_drops_empty_values_and_factory_templates() {
    let board = Board::from_firmware(|name| match name {
        "BaseBoardManufacturer" => Some("   ".into()),
        "BaseBoardProduct" => Some("Default string".into()),
        "BaseBoardVersion" => Some("Not Applicable".into()),
        "BIOSVendor" => Some("Contoso Firmware".into()),
        _ => None,
    });
    assert_eq!(board.manufacturer, None);
    assert_eq!(board.model, None);
    assert_eq!(board.version, None);
    assert_eq!(board.bios_vendor.as_deref(), Some("Contoso Firmware"));
    assert_eq!(board.bios_version, None);
}
