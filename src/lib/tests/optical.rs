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
}
