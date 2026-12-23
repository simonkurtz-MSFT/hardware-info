use super::*;

// Positive and negative tests
#[test]
fn maps_architecture_codes() {
    assert_eq!(arch_from_code(9), Arch::X64);
    assert_eq!(arch_from_code(12), Arch::Arm64);
    assert_eq!(arch_from_code(0), Arch::Other);
}

#[cfg(windows)]
mod accelerator_properties {
    use super::super::platform::accelerator_from_properties;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_MFG,
    };

    // Positive tests
    #[test]
    fn friendly_name_is_preferred_and_description_is_used_as_a_fallback() {
        for (friendly, expected) in [(Some("Named GPU"), "Named GPU"), (None, "GPU model")] {
            let mut calls = Vec::new();
            let detail = accelerator_from_properties(
                &mut |kind| {
                    calls.push(kind);
                    match kind {
                        SPDRP_DEVICEDESC => Some("GPU model".into()),
                        SPDRP_FRIENDLYNAME => friendly.map(str::to_owned),
                        SPDRP_MFG => Some("Contoso".into()),
                        _ => panic!("unexpected property"),
                    }
                },
                &|| (Some("Driver provider".into()), Some("1.2".into())),
            )
            .unwrap();
            assert_eq!(detail.name, expected);
            assert_eq!(detail.description.as_deref(), Some("GPU model"));
            assert_eq!(detail.manufacturer.as_deref(), Some("Contoso"));
            assert_eq!(detail.driver_provider.as_deref(), Some("Driver provider"));
            assert_eq!(detail.driver_version.as_deref(), Some("1.2"));
            assert_eq!(calls, [SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SPDRP_MFG]);
        }
    }

    // Negative tests
    #[test]
    fn missing_or_virtual_names_skip_manufacturer_and_driver_queries() {
        for friendly in [None, Some("Microsoft Remote Display Adapter")] {
            let mut calls = Vec::new();
            let detail = accelerator_from_properties(
                &mut |kind| {
                    calls.push(kind);
                    match kind {
                        SPDRP_DEVICEDESC => None,
                        SPDRP_FRIENDLYNAME => friendly.map(str::to_owned),
                        _ => panic!("a rejected device must not request more properties"),
                    }
                },
                &|| panic!("a rejected device must not open its driver key"),
            );
            assert_eq!(detail, None);
            assert_eq!(calls, [SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME]);
        }
    }
}
