use super::*;

/// Builds one structure: a 4-byte header, `body` padded to `length`
/// bytes, then the string set.
fn structure(kind: u8, length: usize, body: &[(usize, &[u8])], strings: &[&str]) -> Vec<u8> {
    let mut data = vec![0u8; length];
    data[0] = kind;
    data[1] = length as u8;
    for &(offset, bytes) in body {
        data[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    for text in strings {
        data.extend_from_slice(text.as_bytes());
        data.push(0);
    }
    if strings.is_empty() {
        data.push(0);
    }
    data.push(0);
    data
}

fn end() -> Vec<u8> {
    structure(TYPE_END_OF_TABLE, 4, &[], &[])
}

/// A type 17 structure of the SMBIOS 3.x size (0x34 bytes) with a
/// serial number and an asset tag filled in.
fn module(size: u16, extra: &[(usize, &[u8])]) -> Vec<u8> {
    let mut body: Vec<(usize, Vec<u8>)> = vec![
        (0x0C, size.to_le_bytes().to_vec()),
        (0x0E, vec![0x0D]),
        (0x10, vec![1]),
        (0x12, vec![0x22]),
        (0x15, 5600u16.to_le_bytes().to_vec()),
        (0x17, vec![2]),
        (0x18, vec![3]),
        (0x19, vec![4]),
        (0x1A, vec![5]),
        (0x20, 5200u16.to_le_bytes().to_vec()),
    ];
    body.extend(
        extra
            .iter()
            .map(|&(offset, bytes)| (offset, bytes.to_vec())),
    );
    let body: Vec<(usize, &[u8])> = body.iter().map(|(o, b)| (*o, b.as_slice())).collect();
    structure(
        TYPE_MEMORY_DEVICE,
        0x34,
        &body,
        &[
            "DIMM A1",
            "Contoso Memory",
            "SERIAL-4411-SECRET",
            "ASSET-7788-SECRET",
            "CT16G56C46S5",
        ],
    )
}

fn table(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut all: Vec<u8> = parts.concat();
    all.extend(end());
    all
}

#[cfg(windows)]
#[test]
fn firmware_reads_honor_the_header_length_and_reject_a_failed_transfer() {
    use super::platform::read_with;

    for probe in [0, 8] {
        assert!(
            read_with(|buffer| {
                assert!(buffer.is_empty());
                probe
            })
            .modules
            .is_empty()
        );
    }
    for returned in [0, 8, 17] {
        assert!(
            read_with(|buffer| {
                if buffer.is_empty() {
                    16
                } else {
                    assert_eq!(buffer.len(), 16);
                    returned
                }
            })
            .modules
            .is_empty()
        );
    }

    let first = module(8192, &[]);
    let mut raw = vec![0; 8];
    raw[4..8].copy_from_slice(&(first.len() as u32).to_le_bytes());
    raw.extend(first);
    raw.extend(module(16384, &[]));
    let result = read_with(|buffer| {
        if !buffer.is_empty() {
            buffer.copy_from_slice(&raw);
        }
        raw.len() as u32
    });
    assert_eq!(result.modules.len(), 1);
    assert_eq!(result.modules[0].size_mb, Some(8192));
}

// Positive tests
#[test]
fn reads_a_memory_module() {
    let parsed = parse(&table(&[module(16384, &[])]));
    assert_eq!(
        parsed.modules,
        [MemoryModule {
            locator: Some("DIMM A1".into()),
            populated: true,
            size_mb: Some(16384),
            kind: Some("DDR5"),
            form: Some("SO-DIMM"),
            rated_mts: Some(5600),
            configured_mts: Some(5200),
            manufacturer: Some("Contoso Memory".into()),
            part_number: Some("CT16G56C46S5".into()),
        }]
    );
}

#[test]
fn decodes_supported_memory_technologies_and_form_factors() {
    for (code, expected) in [
        (0x12, "DDR"),
        (0x13, "DDR2"),
        (0x18, "DDR3"),
        (0x1a, "DDR4"),
        (0x1b, "LPDDR"),
        (0x1c, "LPDDR2"),
        (0x1d, "LPDDR3"),
        (0x1e, "LPDDR4"),
        (0x20, "HBM"),
        (0x21, "HBM2"),
        (0x22, "DDR5"),
        (0x23, "LPDDR5"),
        (0x24, "HBM3"),
    ] {
        let parsed = parse(&table(&[module(8192, &[(0x12, &[code])])]));
        assert_eq!(parsed.modules[0].kind, Some(expected));
    }
    for (code, expected) in [
        (0x05, "soldered"),
        (0x0b, "soldered"),
        (0x10, "soldered"),
        (0x09, "DIMM"),
        (0x0c, "RIMM"),
        (0x0d, "SO-DIMM"),
        (0x0f, "FB-DIMM"),
    ] {
        let parsed = parse(&table(&[module(8192, &[(0x0e, &[code])])]));
        assert_eq!(parsed.modules[0].form, Some(expected));
    }
}

// Negative tests
#[test]
fn identifying_strings_never_reach_the_output() {
    let parsed = parse(&table(&[module(16384, &[])]));
    let shown = format!("{parsed:?}");
    for secret in ["SERIAL-4411-SECRET", "ASSET-7788-SECRET"] {
        assert!(!shown.contains(secret), "{secret} leaked: {shown}");
    }
}

#[test]
fn unknown_memory_codes_are_not_assigned_a_type_or_form() {
    let parsed = parse(&table(&[module(8192, &[(0x12, &[0xff]), (0x0e, &[0xff])])]));
    assert_eq!(parsed.modules[0].kind, None);
    assert_eq!(parsed.modules[0].form, None);
    assert_eq!(parsed.modules[0].size_mb, Some(8192));
}

// Positive tests
#[test]
fn reads_sizes_in_every_encoding() {
    let size = |raw: u16, extra: &[(usize, &[u8])]| {
        parse(&table(&[module(raw, extra)])).modules[0].clone()
    };
    assert_eq!(size(0x8000 | 2048, &[]).size_mb, Some(2), "kilobytes");
    assert_eq!(
        size(0x7FFF, &[(0x1C, &65536u32.to_le_bytes())]).size_mb,
        Some(65536),
        "extended size"
    );
    let empty = size(0, &[]);
    assert!(!empty.populated);
    assert_eq!(empty.size_mb, None);
    let unknown = size(0xFFFF, &[]);
    assert!(unknown.populated);
    assert_eq!(unknown.size_mb, None);
}

// Negative tests
#[test]
fn unknown_speeds_read_as_absent() {
    let parsed = parse(&table(&[module(
        8192,
        &[(0x15, &[0xFF, 0xFF]), (0x20, &[0, 0])],
    )]));
    assert_eq!(parsed.modules[0].rated_mts, None);
    assert_eq!(parsed.modules[0].configured_mts, None);
}

#[test]
fn a_short_structure_leaves_newer_fields_absent() {
    // SMBIOS 2.3 memory devices stop before the part number.
    let old = structure(
        TYPE_MEMORY_DEVICE,
        0x1A,
        &[
            (0x0C, &4096u16.to_le_bytes()),
            (0x10, &[1]),
            (0x12, &[0x1A]),
        ],
        &["Slot 0"],
    );
    let module = &parse(&table(&[old])).modules[0];
    assert_eq!(module.size_mb, Some(4096));
    assert_eq!(module.kind, Some("DDR4"));
    assert_eq!(module.part_number, None);
    assert_eq!(module.configured_mts, None);
}

#[test]
fn extended_memory_size_requires_a_complete_extended_field() {
    let short = structure(
        TYPE_MEMORY_DEVICE,
        0x1e,
        &[(0x0C, &0x7fffu16.to_le_bytes())],
        &[],
    );
    let parsed = parse(&table(&[short, module(8192, &[])]));
    assert!(parsed.modules[0].populated);
    assert_eq!(parsed.modules[0].size_mb, None);
    assert_eq!(parsed.modules[1].size_mb, Some(8192));
}

#[test]
fn placeholder_text_reads_as_absent() {
    let part = structure(
        TYPE_MEMORY_DEVICE,
        0x34,
        &[(0x0C, &8192u16.to_le_bytes()), (0x1A, &[1])],
        &["Not Specified"],
    );
    assert_eq!(parse(&table(&[part])).modules[0].part_number, None);
}

#[test]
fn reads_processor_speeds_from_the_first_processor_only() {
    let cpu = |max: u16| {
        structure(
            TYPE_PROCESSOR,
            0x30,
            &[(0x12, &100u16.to_le_bytes()), (0x14, &max.to_le_bytes())],
            &[],
        )
    };
    let parsed = parse(&table(&[cpu(4900), cpu(3000)]));
    assert_eq!(
        parsed.processor,
        Some(ProcessorFirmware {
            max_mhz: Some(4900),
            external_mhz: Some(100),
        })
    );
    assert_eq!(
        parse(&table(&[cpu(0)])).processor.unwrap().max_mhz,
        None,
        "zero means unknown"
    );
}

#[test]
fn ignores_other_structures_and_stops_at_the_end_marker() {
    let other = structure(1, 0x1B, &[(0x04, &[1])], &["Contoso", "Model"]);
    let after_end = module(8192, &[]);
    let mut bytes = table(&[other, module(4096, &[])]);
    bytes.extend(after_end);
    let parsed = parse(&bytes);
    assert_eq!(parsed.modules.len(), 1);
    assert_eq!(parsed.modules[0].size_mb, Some(4096));
    assert_eq!(parsed.processor, None);
}

// Negative tests
#[test]
fn malformed_tables_do_not_panic() {
    assert_eq!(parse(&[]), Smbios::default());
    assert_eq!(parse(&[17, 0x34, 0, 0, 1, 2]), Smbios::default());
    let mut truncated = module(8192, &[]);
    truncated.truncate(20);
    assert_eq!(parse(&truncated), Smbios::default());
    assert_eq!(parse(&[17, 2, 0, 0, 0, 0]), Smbios::default());
}
