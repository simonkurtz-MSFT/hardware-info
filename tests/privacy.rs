//! Privacy guardrails. The CLI and shared library remain offline. The window
//! is offline by default and may make only the narrowly authorized, opt-in
//! GitHub release check. These tests fail loudly if a dependency, a Windows
//! API feature or an imported system library could change that. Adding a new
//! entry to an allowlist below is a deliberate, reviewed privacy decision.

use std::fs;
use std::path::{Path, PathBuf};

/// Crates allowed in the dependency graph.
const ALLOWED_CRATES: &[&str] = &["hardware-info", "windows-sys", "windows-link"];

/// DLLs both executables may import. Anything else, in particular any
/// networking, HTTP, DNS, TLS or crypto-transport library, fails the test.
/// `shell32.dll` is used by the privilege handoff, tray and explicit About links.
/// `ole32.dll` is used only to initialize COM before the UAC shell call.
const ALLOWED_DLLS: &[&str] = &[
    "kernel32.dll",
    "user32.dll",
    "gdi32.dll",
    "advapi32.dll",
    "pdh.dll",
    "setupapi.dll",
    "dwmapi.dll",
    "ntdll.dll",
    "shell32.dll",
    "ole32.dll",
];
/// Additional owner-approved Windows graphics DLLs for the window only.
const ALLOWED_WINDOW_DLLS: &[&str] = &["dxgi.dll", "dxcore.dll", "winhttp.dll"];
const ALLOWED_DLL_PREFIXES: &[&str] = &["api-ms-win-core-", "api-ms-win-crt-"];

/// `windows-sys` feature prefixes that would expose network APIs.
const FORBIDDEN_FEATURE_PREFIXES: &[&str] = &[
    "Win32_NetworkManagement",
    "Win32_Security_Authentication",
    "Win32_Security_Cryptography",
];

/// Tokens that must not appear in the application sources.
const FORBIDDEN_SOURCE_TOKENS: &[&str] = &[
    "std::net",
    "TcpStream",
    "UdpSocket",
    "ToSocketAddrs",
    "Command::new",
    "CreateProcess",
    "OpenProcess(",
    "LoadLibrary",
    "GetProcAddress",
    "ShellExecute",
    "WSAStartup",
    "ws2_32",
    "winhttp",
    "wininet",
];

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("readable source directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "tests") {
                continue;
            }
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

// Negative tests: each guard fails when a privacy boundary is violated.
#[test]
fn dependency_graph_contains_only_allowed_crates() {
    let lock = read(&manifest_dir().join("Cargo.lock"));
    let packages: Vec<&str> = lock
        .lines()
        .filter_map(|line| line.strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .collect();

    assert!(!packages.is_empty(), "Cargo.lock lists no packages");
    let unexpected: Vec<&&str> = packages
        .iter()
        .filter(|name| !ALLOWED_CRATES.contains(*name))
        .collect();
    assert!(
        unexpected.is_empty(),
        "unreviewed crates in Cargo.lock: {unexpected:?}"
    );
}

#[test]
fn windows_sys_features_exclude_network_apis() {
    let manifest = read(&manifest_dir().join("Cargo.toml"));
    for prefix in FORBIDDEN_FEATURE_PREFIXES {
        assert!(
            !manifest.contains(&format!("\"{prefix}")),
            "Cargo.toml enables a forbidden windows-sys feature: {prefix}*"
        );
    }
}

#[test]
fn clipboard_writes_are_confined_to_the_window_and_never_read_clipboard_data() {
    let manifest = read(&manifest_dir().join("Cargo.toml"));
    assert!(manifest.contains("\"Win32_System_DataExchange\""));
    assert!(manifest.contains("\"Win32_System_Memory\""));

    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let window = manifest_dir().join("src").join("ui").join("window.rs");
    let apis = [
        "OpenClipboard(",
        "EmptyClipboard(",
        "SetClipboardData(",
        "CloseClipboard(",
        "GlobalAlloc(",
        "GlobalLock(",
        "GlobalUnlock(",
        "GlobalFree(",
    ];
    for file in files {
        let code = code_only(&read(&file));
        for api in apis {
            assert!(
                !code.contains(api) || file == window,
                "clipboard API `{api}` must remain confined to the window: {}",
                file.display()
            );
        }
        assert!(
            !code.contains("GetClipboardData("),
            "the app must not read clipboard contents: {}",
            file.display()
        );
    }

    let code = code_only(&read(&window));
    for api in apis {
        assert!(code.contains(api), "clipboard writer is missing `{api}`");
    }
    assert!(code.contains("CF_UNICODETEXT_FORMAT: u32 = 13"));
}

#[test]
fn display_configuration_feature_and_apis_are_confined_to_the_window() {
    let manifest = read(&manifest_dir().join("Cargo.toml"));
    assert!(manifest.contains("\"Win32_Devices_Display\""));

    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let window = manifest_dir().join("src").join("ui").join("window.rs");
    let mut violations = Vec::new();
    for file in files {
        let code = code_only(&read(&file));
        for token in [
            "GetDisplayConfigBufferSizes(",
            "QueryDisplayConfig(",
            "DisplayConfigGetDeviceInfo(",
            "DisplayConfigSetDeviceInfo(",
            "SetDisplayConfig(",
        ] {
            if code.contains(token) && file != window {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "display configuration APIs must remain confined to the window: {violations:#?}"
    );

    let code = code_only(&read(&window));
    assert_eq!(code.matches("GetDisplayConfigBufferSizes(").count(), 1);
    assert_eq!(code.matches("QueryDisplayConfig(").count(), 1);
    assert_eq!(code.matches("DisplayConfigGetDeviceInfo(").count(), 2);
    assert!(!code.contains("DisplayConfigSetDeviceInfo("));
    assert!(!code.contains("SetDisplayConfig("));
    assert!(code.contains("DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME"));
    assert!(code.contains("DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME"));
    assert!(code.contains("DISPLAYCONFIG_TARGET_DEVICE_NAME"));
    assert!(!code.contains("monitorDevicePath"));
    assert!(code.contains("monitorFriendlyDeviceName"));
    assert!(!code.contains("serialNumber"));
    assert!(!code.contains("SerialNumber"));
}

#[test]
fn system_power_status_is_confined_to_the_battery_reader() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let mut uses = Vec::new();
    for file in files {
        let code = code_only(&read(&file));
        let count = code.matches("GetSystemPowerStatus(").count();
        if count != 0 {
            uses.push((file, count));
        }
    }
    assert_eq!(
        uses,
        vec![(manifest_dir().join("src").join("lib").join("battery.rs"), 1)]
    );
}

// Regional formatting reads only separators and digit-grouping preferences;
// it must not retrieve a locale name, user identity, or other profile data.
#[test]
fn regional_number_preferences_are_confined_to_three_fields() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    for file in files {
        let code = code_only(&read(&file));
        if is_file_named(&file, "win.rs") {
            assert!(code.contains("use windows_sys::Win32::Globalization::{"));
            assert_eq!(code.matches("GetLocaleInfoEx(").count(), 1);
            assert!(code.contains("GetLocaleInfoEx(null(), kind,"));
            assert!(code.contains("load_number_format(locale_string)"));
            assert_eq!(code.matches("read(LOCALE_").count(), 3);
            for kind in ["LOCALE_STHOUSAND", "LOCALE_SDECIMAL", "LOCALE_SGROUPING"] {
                assert!(code.contains(&format!("read({kind})")));
            }
        } else {
            assert!(!code.contains("Win32::Globalization"), "{}", file.display());
            assert!(!code.contains("GetLocaleInfoEx("), "{}", file.display());
        }
    }
}

/// The source file that may start this program in either privilege mode.
const ELEVATION_FILE: &str = "elevation.rs";
const SHELL_EXECUTE: &str = "ShellExecute";

fn is_file_named(file: &Path, name: &str) -> bool {
    file.file_name().is_some_and(|found| found == name)
}

fn is_browser_handoff(file: &Path) -> bool {
    file == manifest_dir()
        .join("src")
        .join("ui")
        .join("github_links.rs")
}

fn is_release_check(file: &Path) -> bool {
    file == manifest_dir()
        .join("src")
        .join("ui")
        .join("release_check.rs")
}

#[test]
fn sources_contain_no_network_or_process_launching_code() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    assert!(!files.is_empty(), "no sources found to scan");

    let mut violations = Vec::new();
    for file in files {
        let text = read(&file);
        for token in FORBIDDEN_SOURCE_TOKENS {
            // Each exception is pinned separately below; every other token
            // remains forbidden in these files.
            if (*token == SHELL_EXECUTE
                && (is_file_named(&file, ELEVATION_FILE) || is_browser_handoff(&file)))
                || ((*token == "CreateProcess" || *token == "OpenProcess(")
                    && is_file_named(&file, ELEVATION_FILE))
                || (*token == "winhttp" && is_release_check(&file))
            {
                continue;
            }
            if code_only(&text).contains(token) {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
    }
    assert!(violations.is_empty(), "forbidden code: {violations:#?}");
}

/// The Surface hub transports control commands as well as sensor queries.
/// A read-only handle alone does not restrict the command sent to firmware.
#[test]
fn fan_devices_are_read_only_and_surface_commands_are_closed() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    for file in files {
        let compact = read(&file)
            .split_whitespace()
            .collect::<String>()
            .replace(",)", ")");
        let acpi = is_file_named(&file, "fan.rs");
        let hub = is_file_named(&file, "surface_fan.rs");
        let battery = is_file_named(&file, "battery.rs");
        let storage = is_file_named(&file, "storage.rs");
        assert_eq!(compact.matches("CreateFileW(").count(), usize::from(acpi));
        assert_eq!(
            compact.matches("DeviceIoControl(").count(),
            usize::from(acpi || hub || battery || storage)
        );
        if acpi {
            assert!(compact.contains(concat!(
                "CreateFileW(path.as_ptr(),GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,",
                "null(),OPEN_EXISTING,flags,null_mut())"
            )));
        }
        if battery {
            assert!(compact.contains("read_port_with_open(path,crate::fan::open_read_only"));
            assert!(compact.contains("enumQuery{Tag,Information,Status,}"));
            assert!(compact.contains(
                "matchself{Self::Tag=>IOCTL_BATTERY_QUERY_TAG,Self::Information=>IOCTL_BATTERY_QUERY_INFORMATION,Self::Status=>IOCTL_BATTERY_QUERY_STATUS,}"
            ));
            assert!(
                compact.contains(
                    "DeviceIoControl(handle,kind.code(),input,input_len,output,output_len,"
                )
            );
            assert!(compact.contains("InformationLevel:BatteryInformation"));
            assert_eq!(compact.matches("query(control,Query::").count(), 3);
            assert!(!compact.contains("IOCTL_BATTERY_SET_INFORMATION"));
        }
        if storage {
            assert!(compact.contains(
                "crate::fan::device_paths_with(&GUID_DEVINTERFACE_DISK,&mutstorage_model)"
            ));
            assert!(compact.contains("read_device_with(path,label,crate::fan::open_read_only"));
            assert!(compact.contains(
                "enumQuery{Capacity,Connection,DeviceTemperature,AdapterTemperature,NvmeHealth,}"
            ));
            assert!(compact.contains("STORAGE_DEVICE_PROPERTY:u32=0;"));
            assert!(compact.contains("SPDRP_DEVICEDESC"));
            assert!(compact.contains("Query::Capacity=>IOCTL_DISK_GET_LENGTH_INFO"));
            assert!(compact.contains("IOCTL_STORAGE_QUERY_PROPERTY"));
            assert!(compact.contains("STORAGE_DEVICE_TEMPERATURE_PROPERTY"));
            assert!(compact.contains("STORAGE_ADAPTER_TEMPERATURE_PROPERTY"));
            assert!(compact.contains("STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY"));
            assert!(!compact.contains("IOCTL_STORAGE_SET_PROPERTY"));
            assert!(!compact.contains("IOCTL_STORAGE_PROTOCOL_COMMAND"));
            assert!(!compact.contains("StorageDeviceUniqueIdProperty"));
        }
        if hub {
            assert!(compact.contains("open_hub_with(path,open_read_only)"));
            assert!(compact.contains("constSEND_COMMAND:u32=0x0400_1c48;"));
            assert!(compact.contains(concat!(
                "fnframe(self)->[u8;7]{matchself{",
                "Self::Count=>[5,1,0,1,3,0,0],",
                "Self::Fan1=>[5,1,1,1,1,0,0],",
                "Self::Fan2=>[5,1,2,1,1,0,0],}}"
            )));
            assert!(compact.contains("input:request.frame(),"));
            assert_eq!(compact.matches("transfer.input").count(), 2);
            assert!(compact.contains(
                "DeviceIoControl(device,SEND_COMMAND,transfer.input.as_ptr().cast(),transfer.input.len()asu32,"
            ));
        }
    }
}

fn elevation_source() -> String {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let modules: Vec<_> = files
        .iter()
        .filter(|file| is_file_named(file, ELEVATION_FILE))
        .collect();
    assert_eq!(
        modules.len(),
        1,
        "expected exactly one {ELEVATION_FILE}: {modules:?}"
    );
    read(modules[0])
}

/// The privilege handoff may start only this executable, either through UAC
/// or with the interactive shell's standard token. The Shell API arguments and
/// process/token inspection stay confined to the reviewed handoff module.
#[test]
fn privilege_handoff_starts_and_verifies_only_this_executable() {
    let text = elevation_source();
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace(",)", ")");

    assert_eq!(
        compact.matches("ShellExecuteExW(").count(),
        1,
        "{ELEVATION_FILE} must use one UAC ShellExecuteExW call"
    );
    assert_eq!(
        compact.matches("CreateProcessWithTokenW(").count(),
        1,
        "standard mode uses one token-based launch"
    );
    assert_eq!(compact.matches("OpenProcess(").count(), 1);
    assert_eq!(compact.matches("OpenProcessToken(").count(), 3);
    assert_eq!(compact.matches("GetTokenInformation(").count(), 1);
    assert_eq!(compact.matches("CoInitializeEx(").count(), 1);
    assert_eq!(compact.matches("CoUninitialize(").count(), 1);
    assert_eq!(compact.matches("GetShellWindow()").count(), 1);
    assert_eq!(compact.matches("GetWindowThreadProcessId(").count(), 1);
    assert!(compact.contains("OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,process_id)"));
    assert!(compact.contains("GetWindowThreadProcessId(shell,&mutprocess_id)"));
    assert!(compact.contains("OpenProcessToken(process,TOKEN_QUERY|TOKEN_DUPLICATE,&muttoken)"));
    assert!(compact.contains("letprimary=duplicate_token(token,TOKEN_QUERY|TOKEN_ASSIGN_PRIMARY|TOKEN_DUPLICATE|TOKEN_ADJUST_DEFAULT|TOKEN_ADJUST_SESSIONID,TokenPrimary)?;"));
    assert!(compact.contains("QueryFullProcessImageNameW("));
    assert!(compact.contains("TokenElevation"));
    assert!(compact.contains("DuplicateTokenEx("));

    // The elevated launch targets only this executable, through the ordinary
    // UAC verb, with the generated settings payload and a process handle.
    assert!(
        compact.contains("info.lpVerb=verb.as_ptr();")
            && compact.contains("info.lpFile=path.as_ptr();")
            && compact.contains("info.lpParameters=parameters.as_ptr();")
            && compact.contains("info.fMask=SEE_MASK_NOCLOSEPROCESS|SEE_MASK_NOASYNC;")
    );
    assert!(compact.contains("letverb=wide(\"runas\");"));
    assert!(compact.contains("letparameters=wide(arguments);"));
    assert!(compact.contains("ShellExecuteExW(&mutinfo)"));
    assert!(compact.contains("GetModuleFileNameW(null_mut(),"));
    assert!(!compact.contains("current_exe"));
    assert!(!compact.contains("ShellExecuteW("));
    assert!(!compact.contains("Command::new"));

    // The standard-user launch is bound to the shell's non-elevated token and
    // the same executable path; neither a caller-supplied path nor credentials
    // can become a launch target.
    assert!(compact.contains("handoff::validate_standard_token(profile.is_elevated())?;"));
    assert!(compact.contains("CreateProcessWithTokenW(profile.primary_handle(),0,"));
    assert!(compact.contains("path.as_ptr(),command_line.as_mut_ptr(),0,null(),null(),"));
    assert!(
        compact.contains("letmutcommand_line=wide(&format!(\"\\\"{path_text}\\\"{arguments}\"));")
    );
    assert!(compact.contains("letstartup=standard_startup_info();"));
    assert!(!compact.contains("startup.lpDesktop="));
    let handoff = read(&manifest_dir().join("src").join("ui").join("handoff.rs"));
    let handoff = handoff
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    assert!(handoff.contains(
        "matchelevated{Some(false)=>Ok(()),Some(true)=>Err(HandoffError::StandardTokenElevated),None=>Err(HandoffError::StandardTokenUnknown),}"
    ));
    let window = read(&manifest_dir().join("src").join("ui").join("window.rs"));
    let window = window.split_whitespace().collect::<String>();
    assert!(window.contains("letarguments=handoff::arguments(request);"));
    assert!(
        window.contains("PostMessageW(self.child_window,WM_NULL,HANDOFF_COMMIT_MARKER,0,)")
            && window.contains("ifmessage==WM_NULL&&wparam==HANDOFF_COMMIT_MARKER&&lparam==0")
    );
    assert!(!window.contains("WM_HANDOFF_COMMIT"));
}

#[test]
fn process_token_and_impersonated_profile_apis_stay_confined() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let mut violations = Vec::new();
    for file in files {
        let text = read(&file);
        for token in [
            "OpenProcess(",
            "GetShellWindow(",
            "DuplicateTokenEx(",
            "CreateProcessWithTokenW(",
            "ShellExecuteExW(",
            "TerminateProcess(",
            "CoInitializeEx(",
            "CoUninitialize(",
        ] {
            if text.contains(token) && !is_file_named(&file, ELEVATION_FILE) {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
        for token in ["OpenProcessToken(", "GetTokenInformation("] {
            let shared_win = file == manifest_dir().join("src").join("lib").join("win.rs");
            if text.contains(token) && !is_file_named(&file, ELEVATION_FILE) && !shared_win {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
        for token in [
            "RegOpenCurrentUser(",
            "ImpersonateLoggedOnUser(",
            "RevertToSelf(",
        ] {
            if text.contains(token) && !is_file_named(&file, "settings_store.rs") {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
        if text.contains("GetWindowThreadProcessId(")
            && !is_file_named(&file, ELEVATION_FILE)
            && !is_file_named(&file, "window.rs")
        {
            violations.push(format!("{} queries a window process", file.display()));
        }
    }
    assert!(
        violations.is_empty(),
        "unreviewed process or profile access: {violations:#?}"
    );

    let store = read(
        &manifest_dir()
            .join("src")
            .join("ui")
            .join("settings_store.rs"),
    );
    let compact = store
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    assert_eq!(compact.matches("RegOpenCurrentUser(").count(), 1);
    assert_eq!(compact.matches("ImpersonateLoggedOnUser(").count(), 1);
    assert_eq!(compact.matches("RevertToSelf(").count(), 1);
    assert!(compact.contains("RegOpenCurrentUser(access,&mutroot)"));
    let window = read(&manifest_dir().join("src").join("ui").join("window.rs"));
    let compact = window
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    assert_eq!(compact.matches("GetWindowThreadProcessId(").count(), 2);
    assert!(compact.contains("GetWindowThreadProcessId(window,&mutowner)"));
    assert!(compact.contains("GetWindowThreadProcessId(self.child_window,&mutprocess_id)"));
}

/// The Shell API surface is large (it can open documents and URLs), so only
/// reviewed uses exist: elevation, explicitly activated About links, and the
/// handful of names `tray.rs` needs to draw one notification-area icon.
#[test]
fn only_reviewed_shell_apis_are_used() {
    const ELEVATION_SHELL_NAMES: &[&str] = &[
        "SEE_MASK_NOASYNC",
        "SEE_MASK_NOCLOSEPROCESS",
        "SHELLEXECUTEINFOW",
        "ShellExecuteExW",
    ];
    const BROWSER_SHELL_NAMES: &[&str] = &["ShellExecuteW"];
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);

    let mut violations = Vec::new();
    for file in files {
        let text = read(&file);
        if is_file_named(&file, TRAY_FILE) {
            let mut names = shell_imports(&text);
            names.sort_unstable();
            let mut allowed = TRAY_SHELL_NAMES.to_vec();
            allowed.sort_unstable();
            if names != allowed {
                violations.push(format!(
                    "{} imports {names:?}, expected {allowed:?}",
                    file.display()
                ));
            }
            // One import statement and no use of the Shell path in code.
            if text.matches("UI::Shell").count() != 1 {
                violations.push(format!(
                    "{}: Shell path used outside its import",
                    file.display()
                ));
            }
            continue;
        }
        for line in text.lines() {
            if !line.contains("UI::Shell") {
                continue;
            }
            let mut names = shell_imports(&text);
            names.sort_unstable();
            let expected = if is_file_named(&file, ELEVATION_FILE) {
                let mut expected = ELEVATION_SHELL_NAMES.to_vec();
                expected.sort_unstable();
                expected
            } else if is_browser_handoff(&file) {
                BROWSER_SHELL_NAMES.to_vec()
            } else {
                Vec::new()
            };
            let allowed =
                !expected.is_empty() && names == expected && text.matches("UI::Shell").count() == 1;
            if !allowed {
                violations.push(format!("{}: `{}`", file.display(), line.trim()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "unreviewed Shell API: {violations:#?}"
    );
}

#[test]
fn about_shell_links_open_only_approved_destinations_on_activation() {
    let root = manifest_dir();
    let text = read(&root.join("src").join("ui").join("github_links.rs"));
    let compact = text
        .split_whitespace()
        .collect::<String>()
        .replace(",)", ")");
    assert_eq!(compact.matches("ShellExecuteW(").count(), 5);
    assert_eq!(compact.matches(SHELL_EXECUTE).count(), 6);
    assert_eq!(compact.matches("UI::Shell").count(), 1);
    assert!(compact.contains("pubfnopen_author_website(owner:HWND)->Result<(),isize>"));
    assert!(compact.contains("letverb=wide(\"open\");"));
    assert!(compact.contains("letdestination=wide(AUTHOR_WEBSITE_URL);"));
    assert!(compact.contains("pubfnopen_source_code(owner:HWND)->Result<(),isize>"));
    assert!(compact.contains("letdestination=wide(SOURCE_CODE_URL);"));
    assert!(compact.contains("pubfnopen_privacy_policy(owner:HWND)->Result<(),isize>"));
    assert!(compact.contains("directory.join(\"privacy.txt\")"));
    assert!(compact.contains("join(\"docs\").join(\"privacy.md\")"));
    assert!(!compact.contains("PRIVACY_POLICY_URL"));
    assert!(compact.contains("pubfnopen_license(owner:HWND)->Result<(),isize>"));
    assert!(compact.contains("directory.join(\"license.txt\")"));
    assert!(compact.contains("PathBuf::from(env!(\"CARGO_MANIFEST_DIR\")).join(\"LICENSE\")"));
    assert!(compact.contains("filter(|path|path.is_file())"));
    assert!(compact.matches("wide(").count() >= 4);
    assert!(compact.contains(
        "ShellExecuteW(owner,verb.as_ptr(),destination.as_ptr(),null(),null(),SW_SHOWNORMAL)"
    ));
    assert!(compact.contains("ifresult>32{Ok(())}else{Err(result)}"));

    let packager = read(
        &root
            .join(".github")
            .join("scripts")
            .join("package-msix.ps1"),
    );
    assert!(packager.contains("privacy-text.cjs"));
    assert!(packager.contains("docs\\privacy.md"));
    assert!(packager.contains("'privacy.txt'"));

    let menu = read(&root.join("src").join("ui").join("menu.rs"));
    assert!(
        menu.contains("pub const AUTHOR_WEBSITE_URL: &str = \"https://www.simondoescloud.com\";")
    );
    assert!(menu.contains(
        "pub const SOURCE_CODE_URL: &str = \"https://github.com/simonkurtz-MSFT/hardware-info\";"
    ));
    assert!(!menu.contains("https://github.com/simonkurtz-MSFT/hardware-info/blob/v"));
    assert!(!menu.contains("\"/docs/privacy.md\""));
    let mut files = Vec::new();
    rust_sources(&root.join("src"), &mut files);
    for file in files {
        let text = read(&file);
        let calls = text.matches("open_author_website(").count();
        let source_calls = text.matches("open_source_code(").count();
        let privacy_calls = text.matches("open_privacy_policy(").count();
        let license_calls = text.matches("open_license(").count();
        let window = file == root.join("src").join("ui").join("window.rs");
        assert_eq!(calls, usize::from(window || is_browser_handoff(&file)));
        assert_eq!(
            source_calls,
            usize::from(window || is_browser_handoff(&file))
        );
        assert_eq!(
            privacy_calls,
            usize::from(window || is_browser_handoff(&file))
        );
        assert_eq!(
            license_calls,
            usize::from(window || is_browser_handoff(&file))
        );
        if window {
            let compact = text.split_whitespace().collect::<String>();
            assert!(compact.contains(concat!(
                "ifmessage==WM_COMMAND&&wparam==menu::ID_AUTHOR_WEBSITEasusize&&lparam==0{",
                "ifletErr(code)=crate::github_links::open_author_website(hwnd)"
            )));
            assert!(compact.contains(concat!(
                "ifmessage==WM_COMMAND&&wparam==menu::ID_SOURCE_CODEasusize&&lparam==0{",
                "ifletErr(code)=crate::github_links::open_source_code(hwnd)"
            )));
            assert!(compact.contains(concat!(
                "ifmessage==WM_COMMAND&&wparam==menu::ID_PRIVACY_POLICYasusize&&lparam==0{",
                "ifletErr(code)=crate::github_links::open_privacy_policy(hwnd)"
            )));
            assert!(compact.contains(concat!(
                "ifmessage==WM_COMMAND&&wparam==menu::ID_LICENSEasusize&&lparam==0{",
                "ifletErr(code)=crate::github_links::open_license(hwnd)"
            )));
        }
    }
}

/// The only source file that may talk to the notification area, and the only
/// names it may import from the Shell: add, version and delete one icon.
const TRAY_FILE: &str = "tray.rs";
const TRAY_SHELL_NAMES: &[&str] = &[
    "NIF_ICON",
    "NIF_MESSAGE",
    "NIF_SHOWTIP",
    "NIF_TIP",
    "NIM_ADD",
    "NIM_DELETE",
    "NIM_SETVERSION",
    "NIN_SELECT",
    "NOTIFYICONDATAW",
    "NOTIFYICON_VERSION_4",
    "Shell_NotifyIconW",
];

/// The names a source file imports in `use windows_sys::Win32::UI::Shell::{..};`.
fn shell_imports(text: &str) -> Vec<&str> {
    let Some(start) = text.find("UI::Shell::{") else {
        let Some(start) = text.find("UI::Shell::") else {
            return Vec::new();
        };
        let name = text[start + "UI::Shell::".len()..]
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        return (!name.is_empty()).then_some(name).into_iter().collect();
    };
    let rest = &text[start + "UI::Shell::{".len()..];
    let end = rest
        .find("};")
        .expect("the import statement ends with `};`");
    rest[..end]
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

fn tray_source() -> String {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let modules: Vec<_> = files
        .iter()
        .filter(|file| is_file_named(file, TRAY_FILE))
        .collect();
    assert_eq!(
        modules.len(),
        1,
        "expected exactly one {TRAY_FILE}: {modules:?}"
    );
    read(modules[0])
}

/// The tray shows one local icon and nothing more: no balloon notifications
/// (which carry text from the program to the shell's notification center), no
/// other message than add, version and delete, and one fixed tooltip.
#[test]
fn the_tray_only_adds_versions_and_deletes_one_local_icon() {
    let text = tray_source();
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();

    // `add` makes three calls and `remove` one.
    assert_eq!(compact.matches("Shell_NotifyIconW(").count(), 4);
    assert_eq!(compact.matches("Shell_NotifyIconW(NIM_ADD,").count(), 1);
    assert_eq!(
        compact.matches("Shell_NotifyIconW(NIM_SETVERSION,").count(),
        1
    );
    assert_eq!(compact.matches("Shell_NotifyIconW(NIM_DELETE,").count(), 2);
    for forbidden in [
        "NIM_MODIFY",
        "NIM_SETFOCUS",
        "NIF_INFO",
        "NIF_GUID",
        "szInfo",
        "dwInfoFlags",
        "hBalloonIcon",
        "guidItem",
    ] {
        assert!(!compact.contains(forbidden), "tray.rs uses `{forbidden}`");
    }
    // Events come back only to this program's own window.
    assert!(compact.contains("data.uCallbackMessage=WM_TRAY;"));
    assert!(compact.contains("constTIP:&str=\"HardwareInfo\";"));
}

/// Tray recovery must not broadcast or share readings with other windows.
#[test]
fn tray_recovery_targets_hardware_info_and_sends_only_the_privilege_flag() {
    let text = read(&manifest_dir().join("src").join("ui").join("window.rs"));
    assert!(text.contains("const WINDOW_CLASS: &str = \"HardwareInfoWindow\";"));
    assert!(text.contains(r#"const WINDOW_TITLE: &str = "\u{00a0}\u{00a0}Hardware Info";"#));
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("letclass_name=wide(WINDOW_CLASS);lettitle=wide(WINDOW_TITLE);"));
    assert_eq!(
        compact
            .matches("letclass=wide(WINDOW_CLASS);lettitle=wide(WINDOW_TITLE);")
            .count(),
        2
    );
    assert!(
        compact
            .contains("hwnd=unsafe{FindWindowExW(null_mut(),hwnd,class.as_ptr(),title.as_ptr())}")
    );
    assert_eq!(compact.matches("SendMessageTimeoutW(").count(), 2);
    assert!(compact.contains("SendMessageTimeoutW(hwnd,WM_RECOVER_TRAY,usize::from(elevated),0,"));
    assert!(compact.contains("SendMessageTimeoutW(self.ownerasHWND,WM_HIDE_FOR_HANDOFF,0,0,"));
    assert!(compact.contains("window_has_version(hwnd,env!(\"CARGO_PKG_VERSION\"))"));
}

/// The version marker contains no payload and only grants synchronization to
/// other processes; it must not migrate into the CLI or hardware library.
#[test]
fn version_reservation_is_confined_to_the_window_and_grants_no_mutation() {
    let window = manifest_dir().join("src").join("ui").join("window.rs");
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    for file in files {
        let code = code_only(&read(&file));
        if file != window {
            for api in ["CreateMutexW(", "OpenMutexW(", "AddAccessAllowedAce("] {
                assert!(!code.contains(api), "{} uses {api}", file.display());
            }
        }
    }
    let compact: String = code_only(&read(&window))
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(compact.matches("CreateMutexW(").count(), 1);
    assert_eq!(compact.matches("OpenMutexW(").count(), 2);
    assert_eq!(compact.matches("AddAccessAllowedAce(").count(), 1);
    assert!(compact.contains("ACL_REVISION,SYNCHRONIZATION_SYNCHRONIZE,sid.as_mut_ptr().cast()"));
    assert!(compact.contains("version_name(env!(\"CARGO_PKG_VERSION\"))"));
}

/// Letting one message past the integrity filter is what lets an elevated
/// window hear Explorer's "taskbar was recreated" broadcast. It is confined
/// to that one registered message.
#[test]
fn only_the_tray_changes_a_message_filter_and_only_for_the_taskbar_message() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    for file in files {
        if is_file_named(&file, TRAY_FILE) {
            continue;
        }
        assert!(
            !read(&file).contains("ChangeWindowMessageFilter"),
            "{} changes a message filter",
            file.display()
        );
    }

    let text = tray_source();
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace(",)", ")");
    // The import plus one call, and no variant other than the `Ex` one.
    assert_eq!(compact.matches("ChangeWindowMessageFilter").count(), 2);
    assert_eq!(
        compact
            .matches("ChangeWindowMessageFilterEx(hwnd,message,MSGFLT_ALLOW,null_mut())")
            .count(),
        1
    );
    assert_eq!(compact.matches("RegisterWindowMessageW(").count(), 1);
    assert_eq!(compact.matches("wide(").count(), 3, "three strings");
    assert!(compact.contains("letname=wide(\"TaskbarCreated\");"));
}

/// APIs that write to the registry or the file system. Only the settings
/// store may use them, and it saves user preferences, never readings.
const WRITE_TOKENS: &[&str] = &[
    "RegSetValue",
    "RegSetKeyValue",
    "RegCreateKey",
    "RegDeleteKey",
    "RegDeleteValue",
    "std::fs",
    "File::create",
    "OpenOptions",
    "WriteFile",
];
const WRITE_ALLOWED_IN: &str = "settings_store.rs";

#[test]
fn only_the_settings_store_writes_anything() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);

    let mut violations = Vec::new();
    for file in files {
        if file
            .file_name()
            .is_some_and(|name| name == WRITE_ALLOWED_IN)
        {
            continue;
        }
        let text = read(&file);
        for token in WRITE_TOKENS {
            if text.contains(token) {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "writes outside {WRITE_ALLOWED_IN}: {violations:#?}"
    );
}

#[test]
fn the_settings_store_writes_only_its_own_key() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);
    let stores: Vec<_> = files
        .iter()
        .filter(|file| {
            file.file_name()
                .is_some_and(|name| name == WRITE_ALLOWED_IN)
        })
        .collect();
    assert_eq!(
        stores.len(),
        1,
        "expected exactly one {WRITE_ALLOWED_IN}: {stores:?}"
    );
    let text = read(stores[0]);
    assert!(
        text.contains("const KEY: &str = \"Software\\\\Hardware Info\";"),
        "the settings key changed; review what the store writes"
    );
    let code = code_only(&text);
    // Impersonation scopes HKCU to the interactive profile without reading
    // names or identifiers or opening another hive directly.
    assert!(code.contains("RegOpenCurrentUser(access, &mut root)"));
    assert!(code.contains("ImpersonateLoggedOnUser(profile_token as _)"));
    assert!(code.contains("RevertToSelf()"));
    assert!(!code.contains("RegOpenKeyExW"));
    assert!(!code.contains("RegOpenKeyW"));
    assert!(!code.contains("HKEY_USERS"));
    assert!(!code.contains("HKEY_LOCAL_MACHINE"));
    assert!(!code.contains("HKEY_CLASSES_ROOT"));
    assert!(!code.contains("std::fs"));
}

#[test]
fn label_alignment_persistence_is_a_preference_only() {
    let store = read(
        &manifest_dir()
            .join("src")
            .join("ui")
            .join("settings_store.rs"),
    );
    let code = code_only(&store);
    assert!(
        code.contains("const LABEL_ALIGNMENT_VALUE: &str = \"LabelAlignment\";"),
        "label alignment registry value must be pinned"
    );
    assert!(code.contains("(LABEL_ALIGNMENT_VALUE, label_alignment)"));
    assert!(!code.contains("LabelAlignment\", sensor"));
}

#[test]
// Positive test: the selected channel is one saved user preference.
fn release_check_channel_is_saved_as_one_opt_in_preference() {
    let store = read(
        &manifest_dir()
            .join("src")
            .join("ui")
            .join("settings_store.rs"),
    );
    let code = code_only(&store);
    assert!(code.contains("const RELEASE_CHECK_MODE_VALUE: &str = \"ReleaseCheckMode\";"));
    assert!(code.contains("(RELEASE_CHECK_MODE_VALUE, release_check)"));
    assert!(!code.contains("(LEGACY_CHECK_FOR_UPDATES_VALUE,"));
    assert!(!code.contains("(LEGACY_INCLUDE_PRERELEASES_VALUE,"));
}

#[test]
fn window_placement_persists_only_normal_bounds_and_dpi() {
    let store = read(
        &manifest_dir()
            .join("src")
            .join("ui")
            .join("settings_store.rs"),
    );
    let code = code_only(&store);
    for (constant, value) in [
        ("WINDOW_LEFT_VALUE", "WindowLeft"),
        ("WINDOW_TOP_VALUE", "WindowTop"),
        ("WINDOW_WIDTH_VALUE", "WindowWidth"),
        ("WINDOW_HEIGHT_VALUE", "WindowHeight"),
        ("WINDOW_DPI_VALUE", "WindowDpi"),
    ] {
        assert!(
            code.contains(&format!("const {constant}: &str = \"{value}\";")),
            "missing pinned placement value {value}"
        );
    }
    assert!(code.contains("pub fn load_placement("));
    assert!(code.contains("pub fn save_placement("));
    assert!(code.contains("RegOpenCurrentUser(access, &mut root)"));
    assert!(code.contains("const KEY: &str = \"Software\\\\Hardware Info\";"));
}

#[test]
fn accelerator_driver_registry_reads_are_limited_to_descriptive_values() {
    let system = read(&manifest_dir().join("src").join("lib").join("system.rs"));
    let code = code_only(&system);
    assert_eq!(code.matches("SetupDiOpenDevRegKey(").count(), 1);
    assert_eq!(code.matches("registry_sz(key,").count(), 2);
    assert!(code.contains("registry_sz(key, \"ProviderName\")"));
    assert!(code.contains("registry_sz(key, \"DriverVersion\")"));
    assert!(code.contains("DIREG_DRV, KEY_READ"));
}

#[test]
fn adapter_inventory_uses_only_present_device_descriptions() {
    let path = manifest_dir().join("src").join("lib").join("network.rs");
    let code = code_only(&read(&path));
    for api in [
        "SetupDiGetClassDevsW(",
        "SetupDiEnumDeviceInfo(",
        "SetupDiGetDeviceRegistryPropertyW(",
        "SetupDiDestroyDeviceInfoList(",
    ] {
        assert!(code.contains(api), "adapter inventory is missing `{api}`");
    }
    for property in [
        "SPDRP_DEVICEDESC",
        "SPDRP_FRIENDLYNAME",
        "SPDRP_MFG",
        "SPDRP_ENUMERATOR_NAME",
        "SPDRP_SERVICE",
    ] {
        assert!(
            code.contains(property),
            "adapter inventory is missing approved property `{property}`"
        );
    }
    assert!(code.contains("DIGCF_PRESENT"));
    for forbidden in [
        "GetAdaptersAddresses",
        "GetIfTable",
        "GetIfEntry",
        "SPDRP_HARDWAREID",
        "SPDRP_COMPATIBLEIDS",
        "SetupDiGetDeviceInstanceId",
        "BluetoothFindFirstDevice",
        "BluetoothFindFirstRadio",
        "WlanEnumInterfaces",
    ] {
        assert!(
            !code.contains(forbidden),
            "adapter inventory must not use `{forbidden}`"
        );
    }
}

/// Words that name data identifying a machine, its parts or its user. The
/// program shows hardware specifications, never identity, so no source may
/// read, hold or print any of these. Matched case-insensitively against code;
/// comments may name them to explain what is excluded.
const IDENTITY_TOKENS: &[&str] = &[
    "serialnumber",
    "serial_number",
    "assettag",
    "asset_tag",
    "uuid",
    "machineguid",
    "hwprofile",
    "productid",
    "computername",
    "getusername",
    "macaddress",
    "physicaladdress",
    "getadapters",
];

/// The code of `text` without line or block comments.
///
/// Literal contents remain in the returned text because privacy guards also pin
/// approved string and character values. `//` inside a literal is therefore not
/// mistaken for a comment.
fn code_only(text: &str) -> String {
    fn raw_string_end(text: &str, start: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        let mut prefix = start;
        if bytes[prefix] == b'b' || bytes[prefix] == b'c' {
            prefix += 1;
        }
        if bytes.get(prefix) != Some(&b'r') {
            return None;
        }
        prefix += 1;

        let mut hashes = 0;
        while bytes.get(prefix) == Some(&b'#') {
            hashes += 1;
            prefix += 1;
        }
        if bytes.get(prefix) != Some(&b'"') {
            return None;
        }
        prefix += 1;

        let mut cursor = prefix;
        while cursor < bytes.len() {
            if bytes[cursor] == b'"' {
                let mut end = cursor + 1;
                let mut matched = 0;
                while matched < hashes && bytes.get(end) == Some(&b'#') {
                    matched += 1;
                    end += 1;
                }
                if matched == hashes {
                    return Some(end);
                }
            }
            cursor += 1;
        }
        None
    }

    fn char_literal_end(text: &str, start: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        if bytes.get(start) != Some(&b'\'') {
            return None;
        }

        let mut cursor = start + 1;
        if bytes.get(cursor) == Some(&b'\\') {
            cursor += 1;
            if cursor >= bytes.len() {
                return None;
            }
            cursor += 1;
        } else if cursor < bytes.len() {
            let rest = &text[cursor..];
            let ch = rest.chars().next()?;
            cursor += ch.len_utf8();
        }

        if bytes.get(cursor) == Some(&b'\'') {
            Some(cursor + 1)
        } else {
            None
        }
    }

    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;

    while cursor < bytes.len() {
        if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'/') {
            while cursor < bytes.len() && bytes[cursor] != b'\n' {
                output.push(' ');
                cursor += 1;
            }
            continue;
        }

        if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
            let mut depth = 1;
            cursor += 2;
            while cursor < bytes.len() && depth != 0 {
                if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
                    depth += 1;
                    output.push(' ');
                    output.push(' ');
                    cursor += 2;
                } else if bytes[cursor] == b'*' && bytes.get(cursor + 1) == Some(&b'/') {
                    depth -= 1;
                    output.push(' ');
                    output.push(' ');
                    cursor += 2;
                } else {
                    if bytes[cursor] == b'\n' {
                        output.push('\n');
                    } else {
                        output.push(' ');
                    }
                    cursor += 1;
                }
            }
            continue;
        }

        if let Some(end) = raw_string_end(text, cursor) {
            output.push_str(&text[cursor..end]);
            cursor = end;
            continue;
        }

        if bytes[cursor] == b'"' {
            let start = cursor;
            cursor += 1;
            while cursor < bytes.len() {
                if bytes[cursor] == b'\\' {
                    cursor = (cursor + 2).min(bytes.len());
                } else if bytes[cursor] == b'"' {
                    cursor += 1;
                    break;
                } else {
                    cursor += 1;
                }
            }
            output.push_str(&text[start..cursor]);
            continue;
        }

        if let Some(end) = char_literal_end(text, cursor) {
            output.push_str(&text[cursor..end]);
            cursor = end;
            continue;
        }

        let ch = text[cursor..]
            .chars()
            .next()
            .expect("cursor inside source text");
        output.push(ch);
        cursor += ch.len_utf8();
    }

    output
}

#[test]
fn code_only_preserves_literals_and_removes_comment_syntax() {
    let source = concat!(
        "let url = \"https://example.invalid/\";\n",
        "let escaped = \"a \\\"//\\\" quote\";\n",
        "let slash = '/';\n",
        "let raw = r#\"//not-a-comment/*\"#;\n",
        "let byte_raw = br#\"TcpStream // bytes\"#;\n",
        "// Command::new(\"comment-only\") UdpSocket\n",
        "/* outer // CreateProcess /* inner */ */\n",
        "let byte = b'x';\n",
    );

    let code = code_only(source);
    assert!(code.contains("https://example.invalid"));
    assert!(code.contains("a \\\"//\\\" quote"));
    assert!(code.contains("let slash = '/'"));
    assert!(code.contains("//not-a-comment/*"));
    assert!(code.contains("TcpStream // bytes"));
    assert!(code.contains("let byte = b'x'"));
    assert!(!code.contains("Command::new"));
    assert!(!code.contains("UdpSocket"));
    assert!(!code.contains("CreateProcess"));
}

#[test]
fn sources_never_touch_identifying_data() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);

    let mut violations = Vec::new();
    for file in files {
        let code = code_only(&read(&file)).to_lowercase();
        for token in IDENTITY_TOKENS {
            if code.contains(token) {
                violations.push(format!("{} uses `{token}`", file.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "identifying data must never be read: {violations:#?}"
    );
}

const SMBIOS_FILE: &str = "smbios.rs";

#[test]
fn only_the_smbios_parser_reads_the_firmware_table() {
    let mut files = Vec::new();
    rust_sources(&manifest_dir().join("src"), &mut files);

    let violations: Vec<_> = files
        .iter()
        .filter(|file| !is_file_named(file, SMBIOS_FILE))
        .filter(|file| read(file).contains("GetSystemFirmwareTable"))
        .collect();
    assert!(
        violations.is_empty(),
        "the firmware table also holds serial numbers; only {SMBIOS_FILE} may read it: {violations:?}"
    );
}

/// The firmware table holds identifying strings next to the fields shown, so
/// the parser reads fields by fixed offset and this list is complete: a new
/// read, for instance of the serial number or asset tag, fails here until the
/// owner approves it.
#[test]
fn the_smbios_parser_reads_only_whitelisted_fields() {
    const ALLOWED_READS: &[&str] = &[
        // Processor: external clock, maximum speed.
        "u16_at(0x12)",
        "u16_at(0x14)",
        // Memory device: size, extended size, form factor, type, speeds.
        "u16_at(0x0C)",
        "u32_at(0x1C)",
        "u8_at(0x0E)",
        "u8_at(0x12)",
        "u16_at(0x15)",
        "u16_at(0x20)",
        // Memory device strings: locator, manufacturer, part number.
        "string_at(0x10)",
        "string_at(0x17)",
        "string_at(0x1A)",
    ];

    let path = manifest_dir().join("src").join("lib").join(SMBIOS_FILE);
    let text = read(&path);
    let production: String = text
        .split("#[cfg(test)]")
        .next()
        .expect("source text")
        .split_whitespace()
        .collect();

    // Every call of a field reader, whatever it is called on. The readers'
    // own definitions and their internal forwarding (`offset`) are skipped.
    let mut reads: Vec<String> = Vec::new();
    for reader in ["u8_at", "u16_at", "u32_at", "string_at"] {
        for (start, _) in production.match_indices(&format!("{reader}(")) {
            let args = production[start + reader.len() + 1..]
                .split(')')
                .next()
                .unwrap_or("");
            if args != "offset" && !args.starts_with("&self") {
                reads.push(format!("{reader}({args})"));
            }
        }
    }
    reads.sort();
    reads.dedup();

    let mut allowed: Vec<String> = ALLOWED_READS.iter().map(|s| s.to_string()).collect();
    allowed.sort();
    assert_eq!(
        reads, allowed,
        "the SMBIOS fields read changed; review them for identifying data"
    );
}

fn u16_at(data: &[u8], offset: usize) -> usize {
    usize::from(u16::from_le_bytes([data[offset], data[offset + 1]]))
}

fn u32_at(data: &[u8], offset: usize) -> usize {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]) as usize
}

/// Names of every DLL a PE32+ image imports (regular and delay-load).
fn imported_dlls(image: &[u8]) -> Vec<String> {
    assert_eq!(&image[..2], b"MZ", "not a PE image");
    let pe = u32_at(image, 0x3C);
    assert_eq!(&image[pe..pe + 4], b"PE\0\0", "missing PE signature");

    let section_count = u16_at(image, pe + 6);
    let optional_size = u16_at(image, pe + 20);
    let optional = pe + 24;
    assert_eq!(u16_at(image, optional), 0x20B, "expected a PE32+ image");

    // (VirtualAddress, VirtualSize, PointerToRawData) per section.
    let sections_start = optional + optional_size;
    let sections: Vec<(usize, usize, usize)> = (0..section_count)
        .map(|i| {
            let s = sections_start + i * 40;
            (
                u32_at(image, s + 12),
                u32_at(image, s + 8),
                u32_at(image, s + 20),
            )
        })
        .collect();
    let to_offset = |rva: usize| -> usize {
        let (va, _, raw) = sections
            .iter()
            .copied()
            .find(|&(va, size, _)| rva >= va && rva < va + size.max(1))
            .unwrap_or_else(|| panic!("RVA {rva:#x} is outside every section"));
        rva - va + raw
    };
    let read_name = |rva: usize| -> String {
        let start = to_offset(rva);
        let end = image[start..]
            .iter()
            .position(|&b| b == 0)
            .expect("terminated name");
        String::from_utf8_lossy(&image[start..start + end]).to_lowercase()
    };

    // Data directories start 112 bytes into the PE32+ optional header.
    let directory = |index: usize| -> (usize, usize) {
        let at = optional + 112 + index * 8;
        (u32_at(image, at), u32_at(image, at + 4))
    };

    let mut names = Vec::new();
    let (import_rva, import_size) = directory(1);
    if import_size != 0 {
        let mut at = to_offset(import_rva);
        while image[at..at + 20].iter().any(|&b| b != 0) {
            names.push(read_name(u32_at(image, at + 12)));
            at += 20;
        }
    }
    let (delay_rva, delay_size) = directory(13);
    if delay_size != 0 {
        let mut at = to_offset(delay_rva);
        while image[at..at + 32].iter().any(|&b| b != 0) {
            names.push(read_name(u32_at(image, at + 4)));
            at += 32;
        }
    }
    names
}

fn is_allowed_dll(name: &str, window: bool) -> bool {
    ALLOWED_DLLS.contains(&name)
        || (window && ALLOWED_WINDOW_DLLS.contains(&name))
        || ALLOWED_DLL_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

fn assert_imports_allowed(binary: &str, window: bool) {
    let image = fs::read(binary).unwrap_or_else(|e| panic!("cannot read {binary}: {e}"));
    let dlls = imported_dlls(&image);
    assert!(
        dlls.iter().any(|name| name == "kernel32.dll"),
        "import parsing found no kernel32.dll in {binary}: {dlls:?}"
    );

    let unexpected: Vec<&String> = dlls
        .iter()
        .filter(|name| !is_allowed_dll(name, window))
        .collect();
    assert!(
        unexpected.is_empty(),
        "{binary} imports unreviewed DLLs: {unexpected:?}"
    );
}

#[test]
fn window_executable_imports_no_network_libraries() {
    assert_imports_allowed(env!("CARGO_BIN_EXE_hardware-info"), true);
}

#[test]
fn console_executable_imports_no_network_libraries() {
    assert_imports_allowed(env!("CARGO_BIN_EXE_hardware-info-cli"), false);
}

// Positive test: only the window uses DXCore, without identifiers or process metrics.
#[test]
fn dxcore_access_is_confined_to_the_window() {
    let root = manifest_dir();
    let window = read(&root.join("src/ui/window.rs"));
    assert!(window.contains("DXCoreCreateAdapterFactory"));
    let reader_start = window.find("mod dxcore_reader {").unwrap();
    let reader_end = window[reader_start..].find("\nfn sampling_loop").unwrap() + reader_start;
    let reader = &window[reader_start..reader_end];
    for forbidden in [
        "InstanceLuid",
        "HardwareID",
        "ByProcess",
        "AdapterInUseProcess",
        "GetAdapterByLuid",
    ] {
        assert!(
            !reader.contains(forbidden),
            "DXCore reader must not query identifying or process-specific data: {forbidden}"
        );
    }
    for directory in ["src/lib", "src/cli"] {
        let mut files = Vec::new();
        rust_sources(&root.join(directory), &mut files);
        for file in files {
            assert!(
                !read(&file).contains("DXCore"),
                "DXCore access must remain window-only: {}",
                file.display()
            );
        }
    }

    let window_dlls = imported_dlls(&fs::read(env!("CARGO_BIN_EXE_hardware-info")).unwrap());
    let cli_dlls = imported_dlls(&fs::read(env!("CARGO_BIN_EXE_hardware-info-cli")).unwrap());
    assert!(window_dlls.iter().any(|dll| dll == "dxcore.dll"));
    assert!(!window_dlls.iter().any(|dll| dll == "dxgi.dll"));
    assert!(
        !cli_dlls
            .iter()
            .any(|dll| dll == "dxcore.dll" || dll == "dxgi.dll")
    );
}

#[test]
fn graphics_dlls_are_allowed_only_for_the_window() {
    for dll in ["dxgi.dll", "dxcore.dll"] {
        let names = imported_dlls(&build_pe_importing(dll));
        assert_eq!(names, [dll]);
        assert!(is_allowed_dll(&names[0], true));
        assert!(!is_allowed_dll(&names[0], false));
    }
    for dll in ["ws2_32.dll", "wininet.dll"] {
        assert!(!is_allowed_dll(dll, true));
        assert!(!is_allowed_dll(dll, false));
    }
    assert!(is_allowed_dll("winhttp.dll", true));
    assert!(!is_allowed_dll("winhttp.dll", false));
}

#[test]
fn import_parser_detects_a_network_library() {
    // A minimal PE32+ image importing only ws2_32.dll proves the checker can
    // actually see (and reject) a networking import.
    let image = build_pe_importing("ws2_32.dll");
    assert_eq!(imported_dlls(&image), ["ws2_32.dll"]);
}

/// Builds the smallest PE32+ image with one section and one import.
fn build_pe_importing(dll: &str) -> Vec<u8> {
    const SECTION_RVA: usize = 0x1000;
    const RAW: usize = 0x200;
    let mut image = vec![0u8; RAW + 0x200];

    image[..2].copy_from_slice(b"MZ");
    let pe = 0x80;
    image[0x3C..0x40].copy_from_slice(&(pe as u32).to_le_bytes());
    image[pe..pe + 4].copy_from_slice(b"PE\0\0");
    image[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes()); // sections
    image[pe + 20..pe + 22].copy_from_slice(&240u16.to_le_bytes()); // optional size

    let optional = pe + 24;
    image[optional..optional + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    // Import directory: RVA of the descriptor table and a non-zero size.
    let import_dir = optional + 112 + 8;
    image[import_dir..import_dir + 4].copy_from_slice(&(SECTION_RVA as u32).to_le_bytes());
    image[import_dir + 4..import_dir + 8].copy_from_slice(&40u32.to_le_bytes());

    let section = optional + 240;
    image[section + 8..section + 12].copy_from_slice(&0x200u32.to_le_bytes()); // virtual size
    image[section + 12..section + 16].copy_from_slice(&(SECTION_RVA as u32).to_le_bytes());
    image[section + 20..section + 24].copy_from_slice(&(RAW as u32).to_le_bytes());

    // One descriptor (20 bytes) followed by a zero terminator; its Name field
    // points at the string stored 0x100 bytes into the section.
    let name_rva = SECTION_RVA + 0x100;
    image[RAW + 12..RAW + 16].copy_from_slice(&(name_rva as u32).to_le_bytes());
    image[RAW + 0x100..RAW + 0x100 + dll.len()].copy_from_slice(dll.as_bytes());
    image
}
