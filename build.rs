//! Compile the dashboard artwork and the executables' Windows metadata.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

#[allow(dead_code)]
#[path = "src/ui/icon.rs"]
mod icon;
#[path = "src/ui/icon_file.rs"]
mod icon_file;

fn resource_compiler() -> PathBuf {
    let path = env::var_os("PATH").unwrap_or_default();
    if let Some(rc) = env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("rc.exe"))
        .find(|file| file.is_file())
    {
        return rc;
    }
    // Outside a Developer shell, use the SDK's host tools even for a cross-build.
    let host = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let kits =
        PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK install location"))
            .join(r"Windows Kits\10\bin");
    fs::read_dir(kits)
        .expect("install the Windows SDK or put its rc.exe on PATH")
        .map(|dir| {
            dir.expect("read SDK directory")
                .path()
                .join(host)
                .join("rc.exe")
        })
        .filter(|file| file.is_file())
        .max()
        .expect("Windows SDK rc.exe not found; try a Visual Studio Developer shell")
}

fn executable_metadata(out: &Path, bin: &str, description: &str, original_filename: &str) {
    let version = env!("CARGO_PKG_VERSION");
    let [major, minor, patch] = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ]
    .map(|part| {
        part.parse::<u16>()
            .expect("Windows version component exceeds 65535")
    });
    let flags = if env!("CARGO_PKG_VERSION_PRE").is_empty() {
        0
    } else {
        2
    }; // VS_FF_PRERELEASE
    let author = env!("CARGO_PKG_AUTHORS");
    let icon_resource = if bin == "hardware-info" || bin == "hardware-info-cli" {
        fs::write(out.join("hardware-info.ico"), icon_file::encode())
            .expect("write application icon");
        "1 ICON \"hardware-info.ico\""
    } else {
        ""
    };
    let source = format!(
        r#"
{icon_resource}
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3f
FILEFLAGS {flags}
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "{author}"
            VALUE "FileDescription", "{description}"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "{bin}"
            VALUE "OriginalFilename", "{original_filename}"
            VALUE "ProductName", "Hardware Info"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    let resource = format!("{bin}.rc");
    fs::write(out.join(&resource), source).expect("write version resource");
    let status = Command::new(resource_compiler())
        .current_dir(out)
        .args(["/nologo", "/c65001", &resource])
        .status()
        .expect("run Windows SDK resource compiler");
    assert!(status.success(), "rc.exe failed: {status}");
    println!(
        "cargo:rustc-link-arg-bin={bin}={}",
        out.join(format!("{bin}.res")).display()
    );
}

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
    println!("cargo:rerun-if-changed=src/ui/icon.rs");
    println!("cargo:rerun-if-changed=src/ui/icon_file.rs");
    if env::var("TARGET")
        .expect("Cargo target")
        .ends_with("-windows-msvc")
    {
        executable_metadata(&out, "hardware-info", "Hardware Info", "hardware-info.exe");
        executable_metadata(
            &out,
            "hardware-info-cli",
            "Hardware Info CLI",
            "Hardware Info CLI.exe",
        );
    }
    for name in [
        "system",
        "network",
        "bluetooth",
        "storage",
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
