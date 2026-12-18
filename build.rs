//! Compile the dashboard SVGs to solid rounded rectangles, not runtime XML.
#![forbid(unsafe_code)]

use std::{env, fs, path::PathBuf};

fn layer(line: &str) -> Option<[u8; 8]> {
    let mut attrs = line
        .strip_prefix("<rect ")?
        .strip_suffix("/>")?
        .split_ascii_whitespace();
    let mut attr = |key: &str| {
        attrs
            .next()?
            .strip_prefix(key)?
            .strip_prefix("=\"")?
            .strip_suffix('"')
    };
    let mut number = |key: &str| attr(key)?.parse::<u8>().ok();
    let x = number("x")?;
    let y = number("y")?;
    let w = number("width")?;
    let h = number("height")?;
    let radius = number("rx")?;
    let color = attr("fill")?.strip_prefix('#')?;
    if w == 0
        || h == 0
        || x.checked_add(w)? > 48
        || y.checked_add(h)? > 48
        || radius > w.min(h) / 2
        || color.len() != 6
        || !color.bytes().all(|b| b.is_ascii_hexdigit())
        || attrs.next().is_some()
    {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
    Some([x, y, w, h, radius, r, g, b])
}

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    for name in [
        "system",
        "temperatures",
        "fans",
        "processor",
        "memory",
        "mainboard",
        "app",
        "info",
    ] {
        let path = format!("src/ui/icons/{name}.svg");
        println!("cargo:rerun-if-changed={path}");
        let svg = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut lines = svg.trim().lines().map(str::trim);
        assert_eq!(
            lines.next(),
            Some(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">"#),
            "{path}"
        );
        assert_eq!(lines.next_back(), Some("</svg>"), "{path}");
        let layers: Vec<_> = lines
            .enumerate()
            .flat_map(|(n, line)| {
                layer(line).unwrap_or_else(|| panic!("{path}:{}: unsupported SVG rectangle", n + 2))
            })
            .collect();
        assert!(!layers.is_empty(), "{path}: empty icon");
        fs::write(out.join(name), layers).expect("write compiled dashboard artwork");
    }
}
