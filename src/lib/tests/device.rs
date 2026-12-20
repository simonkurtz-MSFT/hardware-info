use super::*;

// Positive tests
#[test]
fn cleans_whitespace_and_control_characters() {
    assert_eq!(
        clean_text("  Example(R)\t Graphics\u{0} \r\n"),
        Some("Example(R) Graphics".to_string())
    );
    assert_eq!(clean_text(" \t\u{1} "), None);
    assert_eq!(clean_text(""), None);
}

// Negative tests
#[test]
fn recognises_firmware_placeholders() {
    for text in [
        "To be filled by O.E.M.",
        "Default string",
        "System Product Name",
        "System manufacturer",
        "Contoso Product Name DV",
        "Unknown",
        "N/A",
    ] {
        assert!(looks_like_placeholder(text), "{text}");
    }
    for text in [
        "Contoso Laptop 7",
        "XPS 15 9530",
        "ThinkPad X1 Carbon Gen 11",
    ] {
        assert!(!looks_like_placeholder(text), "{text}");
    }
}

// Positive tests
#[test]
fn joins_make_and_model() {
    let device = DeviceInfo::from_firmware(
        Some("Contoso Corporation"),
        Some("Contoso Laptop 7"),
        Some("Contoso"),
    );
    assert!(!device.placeholder);
    assert_eq!(
        device.display_name().as_deref(),
        Some("Contoso Corporation Contoso Laptop 7")
    );
}

#[test]
fn does_not_repeat_a_make_that_the_model_already_starts_with() {
    let device = DeviceInfo::from_firmware(Some("HP"), Some("HP EliteBook 840 G9"), None);
    assert_eq!(
        device.display_name().as_deref(),
        Some("HP EliteBook 840 G9")
    );
}

#[test]
fn adds_the_family_only_when_it_says_something_new() {
    let lenovo = DeviceInfo::from_firmware(
        Some("LENOVO"),
        Some("21HD0001US"),
        Some("ThinkPad X1 Carbon Gen 11"),
    );
    assert_eq!(
        lenovo.display_name().as_deref(),
        Some("LENOVO 21HD0001US (ThinkPad X1 Carbon Gen 11)")
    );
    let family_in_other_case = DeviceInfo::from_firmware(
        Some("Contoso Corporation"),
        Some("Contoso Laptop 7"),
        Some("contoso"),
    );
    assert_eq!(
        family_in_other_case.display_name().as_deref(),
        Some("Contoso Corporation Contoso Laptop 7")
    );
}

// Negative tests
#[test]
fn flags_a_template_model_instead_of_hiding_or_inventing_one() {
    let device = DeviceInfo::from_firmware(
        Some("Contoso"),
        Some("Contoso Product Name DV"),
        Some("Contoso Family DV"),
    );
    assert!(device.placeholder);
    assert_eq!(
        device.display_name().as_deref(),
        Some("Contoso Product Name DV")
    );
}

#[test]
fn reports_nothing_when_the_firmware_reports_nothing() {
    let device = DeviceInfo::from_firmware(None, Some("  "), None);
    assert_eq!(device, DeviceInfo::default());
    assert_eq!(device.display_name(), None);
}

#[test]
fn falls_back_to_whichever_half_is_known() {
    let make = DeviceInfo::from_firmware(Some("Contoso"), None, None);
    assert_eq!(make.display_name().as_deref(), Some("Contoso"));
    let model = DeviceInfo::from_firmware(None, Some("Laptop 7"), None);
    assert_eq!(model.display_name().as_deref(), Some("Laptop 7"));
}

#[test]
fn adapter_names_are_cleaned_and_virtual_adapters_dropped() {
    let names = clean_adapter_names([
        " Example(R) Graphics ",
        "",
        "Microsoft Remote Display Adapter",
        "NVIDIA GeForce RTX 4070",
    ]);
    assert_eq!(names, ["Example(R) Graphics", "NVIDIA GeForce RTX 4070"]);
}
