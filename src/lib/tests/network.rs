use super::*;
use crate::model::{AdapterKind, HardwareAdapter, InventoryAvailability};

fn adapter(kind: AdapterKind, name: &str) -> HardwareAdapter {
    HardwareAdapter {
        kind,
        name: name.into(),
        description: None,
        manufacturer: None,
        bus: None,
    }
}

// Positive tests
#[test]
fn classifies_only_explicit_wireless_and_ethernet_names() {
    assert_eq!(
        classify_network_adapter("Intel Wi-Fi 6 AX201", None),
        AdapterKind::Wifi
    );
    assert_eq!(
        classify_network_adapter("Realtek PCIe GbE Family Controller", None),
        AdapterKind::Ethernet
    );
    assert_eq!(
        classify_network_adapter("Contoso adapter", Some("802.11ac radio")),
        AdapterKind::Wifi
    );
    assert_eq!(
        classify_network_adapter("Contoso adapter", None),
        AdapterKind::OtherNetwork
    );
}

#[test]
fn network_classification_checks_description_case_insensitively_and_prefers_wifi() {
    for (name, description, expected) in [
        ("Adapter", Some("WIRELESS"), AdapterKind::Wifi),
        ("Adapter", Some("802.3 controller"), AdapterKind::Ethernet),
        ("Gigabit Ethernet", Some("WiFi radio"), AdapterKind::Wifi),
        ("Adapter", Some("Bluetooth"), AdapterKind::OtherNetwork),
    ] {
        assert_eq!(classify_network_adapter(name, description), expected);
    }
}

#[test]
fn present_adapter_properties_are_kept_without_connection_state() {
    let adapter = adapter_from_properties(
        AdapterKind::Wifi,
        Some("Fixture Wi-Fi adapter"),
        Some("Fixture wireless device"),
        Some("Fixture maker"),
        Some("PCI"),
    )
    .unwrap();
    assert_eq!(adapter.kind, AdapterKind::Wifi);
    assert_eq!(adapter.name, "Fixture Wi-Fi adapter");
    assert_eq!(adapter.manufacturer.as_deref(), Some("Fixture maker"));
    assert_eq!(adapter.bus.as_deref(), Some("PCI"));
}

#[test]
fn inventory_keeps_multiple_network_adapters_separate_from_bluetooth_radios() {
    let hardware = NetworkHardware {
        network: finish_inventory(
            vec![
                adapter(AdapterKind::Ethernet, "Fixture Ethernet"),
                adapter(AdapterKind::Wifi, "Fixture Wi-Fi"),
            ],
            true,
        ),
        bluetooth: finish_inventory(
            vec![adapter(AdapterKind::Bluetooth, "Fixture Bluetooth radio")],
            true,
        ),
    };
    assert_eq!(
        hardware.network.availability,
        InventoryAvailability::Available
    );
    assert_eq!(hardware.network.adapters.len(), 2);
    assert_eq!(hardware.network.adapters[0].kind, AdapterKind::Ethernet);
    assert_eq!(hardware.network.adapters[1].kind, AdapterKind::Wifi);
    assert_eq!(hardware.bluetooth.adapters.len(), 1);
    assert_eq!(hardware.bluetooth.adapters[0].kind, AdapterKind::Bluetooth);
}

#[test]
fn distinguishes_supported_physical_buses_and_bluetooth_radio_services() {
    assert!(is_physical_enumerator("USB"));
    assert!(is_physical_enumerator("pci"));
    assert!(!is_physical_enumerator("ROOT"));
    assert!(is_bluetooth_radio_service("BTHUSB"));
    assert!(is_bluetooth_radio_service("bthmini"));
    assert!(!is_bluetooth_radio_service("BTHENUM"));
    assert!(is_bluetooth_peripheral_service("BthLEEnum"));
    assert!(is_software_enumerator("BTHENUM"));
    assert!(is_software_enumerator("BTHLEDEVICE"));
}

// Negative tests
#[test]
fn keeps_unavailable_properties_absent_and_uses_description_as_name_fallback() {
    let adapter = adapter_from_properties(
        AdapterKind::Ethernet,
        None,
        Some("Fixture Ethernet controller"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(adapter.name, "Fixture Ethernet controller");
    assert_eq!(adapter.manufacturer, None);
    assert_eq!(adapter.bus, None);
    assert_eq!(
        adapter_from_properties(AdapterKind::Wifi, None, None, None, None),
        None
    );
}

#[test]
fn distinguishes_absent_hardware_from_failed_or_partial_enumeration() {
    assert_eq!(
        finish_inventory(Vec::new(), true).availability,
        InventoryAvailability::NotDetected
    );
    assert_eq!(
        finish_inventory(Vec::new(), false).availability,
        InventoryAvailability::Unavailable
    );
    assert_eq!(
        finish_inventory(vec![adapter(AdapterKind::Wifi, "Fixture")], false).availability,
        InventoryAvailability::Partial
    );
}
