use super::*;

// Positive tests
#[test]
fn optical_kind_is_derived_only_from_descriptive_names() {
    assert_eq!(
        classify("Samsung Blu-ray Drive", None),
        OpticalDriveKind::BluRay
    );
    assert_eq!(classify("HL-DT-ST DVD-RAM", None), OpticalDriveKind::Dvd);
    assert_eq!(classify("Generic CD-ROM Drive", None), OpticalDriveKind::Cd);
    assert_eq!(classify("Optical Disk", None), OpticalDriveKind::Unknown);
}

#[test]
fn recognizes_optical_aliases_and_prefers_higher_capacity_media() {
    for (name, description, expected) in [
        ("Drive", Some("BD-ROM"), OpticalDriveKind::BluRay),
        ("UHD drive", None, OpticalDriveKind::BluRay),
        ("SuperDrive", None, OpticalDriveKind::Dvd),
        ("CD/RW", None, OpticalDriveKind::Cd),
        ("Compact Disc", None, OpticalDriveKind::Cd),
        ("CD drive", None, OpticalDriveKind::Cd),
        ("DVD and CD-ROM", None, OpticalDriveKind::Dvd),
        ("DVD drive", Some("Blu-ray"), OpticalDriveKind::BluRay),
    ] {
        assert_eq!(classify(name, description), expected, "{name}");
    }
}

#[test]
fn optical_description_supplies_a_cleaned_name_when_friendly_name_is_blank() {
    let drive = drive_from_properties(
        Some(" \t "),
        Some("  USB   DVD drive  "),
        Some(" \n "),
        Some(" USB "),
    )
    .unwrap();
    assert_eq!(drive.name, "USB DVD drive");
    assert_eq!(drive.description.as_deref(), Some("USB DVD drive"));
    assert_eq!(drive.kind, OpticalDriveKind::Dvd);
    assert_eq!(drive.manufacturer, None);
    assert_eq!(drive.bus.as_deref(), Some("USB"));
}

#[test]
fn optical_inventory_keeps_multiple_present_drives() {
    let drives = vec![
        drive_from_properties(
            Some("Pioneer BD-ROM"),
            Some("Blu-ray Disk Drive"),
            Some("Pioneer"),
            Some("SCSI"),
        )
        .unwrap(),
        drive_from_properties(Some("USB DVD Drive"), None, None, Some("USB")).unwrap(),
    ];
    let inventory = finish_inventory(drives, true);
    assert_eq!(inventory.availability, InventoryAvailability::Available);
    assert_eq!(inventory.drives.len(), 2);
    assert_eq!(inventory.drives[0].kind, OpticalDriveKind::BluRay);
    assert_eq!(inventory.drives[1].kind, OpticalDriveKind::Dvd);
}

// Negative tests
#[test]
fn optical_inventory_distinguishes_empty_from_unavailable() {
    assert_eq!(
        finish_inventory(Vec::new(), true).availability,
        InventoryAvailability::NotDetected
    );
    assert_eq!(
        finish_inventory(Vec::new(), false).availability,
        InventoryAvailability::Unavailable
    );
}

#[test]
fn optical_property_gaps_and_missing_names_stay_unavailable() {
    let partial = finish_inventory(
        vec![drive_from_properties(Some("Optical Drive"), None, None, None).unwrap()],
        false,
    );
    assert_eq!(partial.availability, InventoryAvailability::Partial);
    assert_eq!(partial.drives[0].manufacturer, None);
    assert_eq!(partial.drives[0].bus, None);
    assert_eq!(drive_from_properties(None, None, None, None), None);
    assert_eq!(
        drive_from_properties(Some(" \t"), Some("\n"), Some("maker"), Some("USB")),
        None
    );
}
