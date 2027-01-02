use super::NumberFormat;

// Positive tests: grouping follows user overrides, including Indic grouping.
#[test]
fn formats_integer_and_decimal_values_for_distinct_locales() {
    let us = NumberFormat::new(",", ".", "3;0").unwrap();
    let de = NumberFormat::new(".", ",", "3;0").unwrap();
    let india = NumberFormat::new(",", ".", "3;2;0").unwrap();
    let ungrouped = NumberFormat::new(",", ".", "0").unwrap();
    assert_eq!(us.integer(1_234_567), "1,234,567");
    assert_eq!(de.integer(46_530), "46.530");
    assert_eq!(de.fixed(-1234.5, 2), "-1.234,50");
    assert_eq!(india.integer(123_456_789), "12,34,56,789");
    assert_eq!(ungrouped.integer(12_345), "12345");
    assert_eq!(
        NumberFormat::new("", ".", "3;0").unwrap().integer(12_345),
        "12345"
    );
    assert_eq!(
        NumberFormat::new(" ", ",", "3;2")
            .unwrap()
            .integer(123_456_789),
        "1234 56 789"
    );
}

// Negative tests: malformed OS data must not silently become a locale.
#[test]
fn rejects_invalid_grouping_and_separators() {
    for (thousands, decimal, grouping) in [
        (",", ".", ""),
        (",", ".", "3;0;2"),
        (",", ".", "3;;0"),
        (",", ".", "3;2;2;2;2;0"),
        (".", ".", "3;0"),
        (",", "", "3;0"),
        (",", "1", "3;0"),
        (",", "\t", "3;0"),
        ("1", ".", "3;0"),
        ("\n", ".", "3;0"),
        (",", ".", "3;a"),
        (",", ".", "3;00"),
    ] {
        assert!(NumberFormat::new(thousands, decimal, grouping).is_none());
    }
}

#[test]
fn non_finite_values_are_not_modified_by_localization() {
    let numbers = NumberFormat::new(".", ",", "3;0").unwrap();
    assert_eq!(numbers.fixed(f64::NAN, 1), "NaN");
    assert_eq!(numbers.fixed(f64::INFINITY, 1), "inf");
    assert_eq!(numbers.fixed(f64::NEG_INFINITY, 1), "-inf");
}
