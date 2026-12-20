use super::*;

fn pair(instance: &str, raw: f64) -> (String, f64) {
    (instance.to_string(), raw)
}

// Positive tests
#[test]
fn converts_tenths_of_kelvin_to_celsius() {
    let celsius = celsius_from_decikelvin(3278.0).expect("plausible reading");
    assert!((celsius - 54.65).abs() < 1e-9);
}

// Negative tests
#[test]
fn rejects_zero_sentinel_and_implausible_values() {
    assert_eq!(celsius_from_decikelvin(0.0), None);
    assert_eq!(celsius_from_decikelvin(2330.0), None, "-40 C placeholder");
    assert_eq!(celsius_from_decikelvin(12000.0), None, "927 C");
    assert_eq!(celsius_from_decikelvin(f64::NAN), None);
}

// Positive tests
#[test]
fn accepts_the_plausible_range_edges() {
    assert!(celsius_from_decikelvin((MIN_PLAUSIBLE_C + 273.15) * 10.0 + 0.1).is_some());
    assert!(celsius_from_decikelvin((MAX_PLAUSIBLE_C + 273.15) * 10.0 - 0.1).is_some());
    assert_eq!(
        celsius_from_decikelvin((MAX_PLAUSIBLE_C + 273.15) * 10.0 + 1.0),
        None
    );
}

#[test]
fn labels_use_the_last_path_segment_in_uppercase() {
    assert_eq!(label_from_instance("\\_SB.TZ01"), "TZ01");
    assert_eq!(label_from_instance("\\_sb.pci0.ec0.tz0a"), "TZ0A");
    assert_eq!(label_from_instance("thrm"), "THRM");
}

#[test]
fn builds_sorted_list_with_unavailable_readings_kept() {
    let list = build_temperatures([
        pair("\\_SB.TZ02", 3364.0),
        pair("\\_SB.TZ01", 3278.0),
        pair("THRM", 0.0),
        pair("_Total", 3000.0),
    ]);
    let labels: Vec<_> = list.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(labels, ["THRM", "TZ01", "TZ02"]);
    assert_eq!(list[0].celsius, None);
    assert!(list[1].celsius.is_some());
}

#[test]
fn disambiguates_colliding_labels_with_the_full_instance() {
    let list = build_temperatures([
        pair("\\_SB.PCI0.TZ01", 3000.0),
        pair("\\_SB.PCI1.TZ01", 3100.0),
        pair("\\_SB.TZ02", 3200.0),
    ]);
    let labels: Vec<_> = list.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(labels, ["_SB.PCI0.TZ01", "_SB.PCI1.TZ01", "TZ02"]);
}

#[test]
fn classifies_a_zone_only_when_its_firmware_name_says_so() {
    for (instance, group) in [
        ("\\_TZ.CPUZ", Group::Cpu),
        ("\\_SB.PCI0.LPCB.EC0.TCPU", Group::Cpu),
        ("\\_TZ.GFXZ", Group::Gpu),
        ("\\_SB.PCI0.GFX0.TZ01", Group::Gpu),
        ("\\_SB.PCI0.PEG0.VGA_.TZ00", Group::Gpu),
        ("\\_TZ.NPU0", Group::Npu),
        ("\\_SB.PCI0.VPU_.TZ01", Group::Npu),
    ] {
        assert_eq!(classify(instance), group, "{instance}");
    }
}

#[test]
fn unidentified_zones_stay_in_the_system_group() {
    for instance in [
        "\\_SB.TZ01",
        "\\_TZ.THRM",
        "\\_SB.PCI0.LPCB.EC0.SKIN",
        "\\_TZ.BATZ",
        "thrm",
        "",
    ] {
        assert_eq!(classify(instance), Group::System, "{instance}");
    }
}

#[test]
fn the_zones_own_name_wins_over_its_parents() {
    assert_eq!(classify("\\_SB.CPU0.GPUZ"), Group::Gpu);
    assert_eq!(classify("\\_SB.GFX0.CPUZ"), Group::Cpu);
}

#[test]
fn built_temperatures_carry_their_group() {
    let list = build_temperatures([
        pair("\\_SB.TZ01", 3278.0),
        pair("\\_TZ.CPUZ", 3300.0),
        pair("\\_SB.PCI0.GFX0.TZ02", 3350.0),
    ]);
    let group_of = |label: &str| list.iter().find(|t| t.label == label).unwrap().group;
    assert_eq!(group_of("TZ01"), Group::System);
    assert_eq!(group_of("CPUZ"), Group::Cpu);
    assert_eq!(group_of("TZ02"), Group::Gpu);
}
