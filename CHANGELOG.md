# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Expand shared-library tests for optical and network classification, storage boundaries, locale
  validation and power-source changes.

## [1.3.3] - 2027-01-02

### Added

- Add a repair workflow for published stable releases that are missing MSIX packages.

### Fixed

- Open the local privacy policy from About and include it in MSIX packages instead of using a
  version-specific GitHub policy link.
- Keep ZIP and MSIX release packaging and repair outputs complete and consistent.

## [1.3.2] - 2026-12-24

### Changed

- Show the local time including seconds alongside the date of the last release check.
- Make the Microsoft Store the README quick start, refresh its application screenshots, and clarify the data visible to GitHub during optional release checks.

### Fixed

- Include stable releases in Pre-release checks and report the newest eligible version by SemVer precedence.

## [1.3.1] - 2026-12-23

### Changed

- Make the MIT License item in About open a plain-text license included in release packages.
- Simplify the README to package essentials and a plain-text quick start.
- Remove redundant release-check disclosure lines from the About menu.
- Separate numbered GPU and NPU inventories and their properties, and distinguish independent DXCore
  adapter groups from SetupAPI devices and unattributed firmware readings.
- Number and visually separate network adapters, Bluetooth radios, optical drives, memory modules,
  batteries and storage devices so each device's properties remain distinguishable.

### Fixed

- Prevent duplicate dashboard launches of the same version within a Windows session while allowing different versions to run side by side.
- Use a maintained 300-pixel Microsoft Store icon source and high-quality package asset downsampling so Store and MSIX logos stay crisp.

## [1.3.0] - 2026-12-23

### Added

- Add optional session-only tracking of temperature and fan-speed lows and highs, off by default.
- Add a contributor-only Developer CLI with PowerShell and Bash entrypoints, one-step native Rust setup and dependency restore, package checks, builds, lint and tests.
  Keep the tooling out of Windows distributables; Linux supports portable-library development only.
- Open a grouped, keyboard-driven Developer CLI menu from either entrypoint when run without arguments in a terminal. Rust workflow commands remain noninteractive.
- Add an explicit Developer CLI command to install MSVC and the Windows SDK or the native Linux build tools before Rust setup.
- Simplify Dev CLI setup and restore prompts by removing redundant setup caveats.
- Add an opt-in synthetic storage refresh measurement and document the baseline and its limitations.
- Add contribution guidance and a dedicated feature request form.
- Show Windows-reported storage model descriptions, connection types and conservative internal/external classifications, including attached external disks exposed as disk interfaces.
- Add local optical-drive hardware inventory for present CD, DVD and Blu-ray devices.
- Add local Ethernet, Wi-Fi and Bluetooth hardware inventory in separate dashboard cards, without collecting connection or peripheral data.
- Add controls to copy visible dashboard values and independently collapse and restore dashboard sections.
- Expand offline regression coverage for device enumeration, firmware decoding, unavailable readings, formatting and native query failures.

### Changed

- Offer structured operating-system, architecture and hardware selections in the issue form.
- Move release-check status into About's Releases section and link About's Privacy section to the
  packaged privacy policy, with a version-specific GitHub fallback.
- Use scalable Windows Fluent copy and information icons for dashboard actions.
- Separate each active display into clearly labelled monitor details, including available manufacturer and model information.
- Bundle a plain-text privacy policy at the ZIP root instead of a documentation folder, and open it from About.
- Simplify the privacy policy and show only its link in About.
- Separate dashboard worker polling and its mailbox from the native window host without changing sampling behavior.
- Add a refactoring evaluation agent and require repository-wide Markdownlint checks for Markdown changes.
- Make battery report fields explicit while preserving CLI rows and session-only dashboard visibility.
- Show the system-wide AC or battery power source; wattage remains unavailable.
- Replace separate release-check toggles with one Off, Release or Pre-release selection, preserving prior explicit opt-ins.
- Document Windows development prerequisites and architecture-specific MSVC linker troubleshooting.

### Fixed

- Restore privilege handoff and tray recovery by using the same caption for creation and discovery.
- Keep the dashboard scrollbar between the full-width menu and footer, even when content fits.
- Pause sensor polling and keep displayed readings fixed during interactive window resizing or moving.
- Start the opted-in release check after startup completes a privilege handoff.
- Make the Windows Developer CLI launcher test return success after verifying expected failures and completing cleanup.
- End dashboard state borrows before capture release, clipboard access, or tray-icon removal can re-enter window handling.
- Restrict Windows network-inventory helpers to Windows and test builds, allowing portable-library lint to run on Linux.

## [1.3.0-beta.2] - 2026-12-23

### Added

- Add contribution guidance and a dedicated feature request form.
- Show Windows-reported storage model descriptions, connection types and conservative internal/external classifications, including attached external disks exposed as disk interfaces.
- Add local optical-drive hardware inventory for present CD, DVD and Blu-ray devices.

### Changed

- Offer structured operating-system, architecture and hardware selections in the issue form.
- Move release-check status into About's Releases section and link About's Privacy section to the
  packaged privacy policy, with a version-specific GitHub fallback.
- Use scalable Windows Fluent copy and information icons for dashboard actions.
- Separate each active display into clearly labelled monitor details, including available manufacturer and model information.

### Fixed

- Restore privilege handoff and tray recovery by using the same caption for creation and discovery.

## [1.3.0-beta.1] - 2026-12-23

### Added

- Add optional session-only tracking of temperature and fan-speed lows and highs, off by default.

### Fixed

- Add left margin between the Hardware Info window title and its icon.

## [1.2.0] - 2026-12-23

### Added

- Add local Ethernet, Wi-Fi and Bluetooth hardware inventory in separate dashboard cards, without collecting connection or peripheral data.
- Add controls to copy visible dashboard values and independently collapse and restore dashboard sections.
- Expand offline regression coverage for device enumeration, firmware decoding, unavailable readings, formatting and native query failures.

### Changed

- Show the system-wide AC or battery power source; wattage remains unavailable.
- Replace separate release-check toggles with one Off, Release or Pre-release selection, preserving prior explicit opt-ins.
- Document Windows development prerequisites and architecture-specific MSVC linker troubleshooting.
- Use the Bluetooth logo for its dashboard card and align card titles with the header controls.

### Fixed

- Keep the dashboard scrollbar between the full-width menu and footer, even when content fits.
- Pause sensor polling and keep displayed readings fixed during interactive window resizing or moving.
- Start the opted-in release check after startup completes a privilege handoff.

## [1.2.0-beta.1] - 2026-12-22

### Added

- Add a copy-icon button to each visible dashboard section; only its currently visible values are
  copied to the local Windows clipboard.
- Allow dashboard sections to collapse independently and restore their collapsed state from the user's saved layout.
- Expand shared-library regression tests for device enumeration, firmware decoding, unavailable readings and formatting.
- Cover native device-query failures, incomplete inventories, sampling fallback and malformed topology responses without accessing physical devices in the new fixtures.

### Changed

- Show the system-wide AC or battery power source reported by `GetSystemPowerStatus`; wattage remains unavailable.
- Clarify release-preparer request scope and distinguish PR preparation from tag and GitHub release publication.
- Replace separate release-check and prerelease toggles with one persisted Off, Release or Pre-release selection, preserving prior explicit opt-ins.

### Fixed

- Keep the scrollbar between the full-width menu and footer, reserving its gutter even when content fits.
- Pause sensor polling and keep displayed readings fixed during interactive window resizing or moving.
  Resume afterward without extra polls from size messages or replaying missed refreshes.

## [1.1.0] - 2026-12-22

### Added

- Added left/right label alignment choices for window label/value rows, with right-aligned labels and vertically aligned colons.
- Added drag-and-drop and keyboard controls for rearranging dashboard sections, with a hand cursor on the drag grip and layout saved in the user's settings.
- Added a single-line fixed footer with a larger font, the installed version, a green link only when a newer release
  is available, privilege context and Hardware Info's own CPU and private working-set memory readings,
  including explicit unavailable CPU-query status.
- Added optional x64 and ARM64 Microsoft Store MSIX packaging with a separate standard-user-only build; package generation waits for reserved Store identity configuration.
- Expanded shared-library regression tests with mocked battery, storage and Surface hub I/O boundaries, including partial responses and OS errors.

### Changed

- Open the Settings menu on hover as well as by click or keyboard.
- Stable release preparation now accumulates changes since the previous stable release, including intervening prereleases, and preserves their changelog history.
- Published stable releases are explicitly marked Latest; prereleases are not.
- Label the battery charge, capacity, retention, state, rate and time estimate in the window.
- Restrict automatic MSIX packaging to the highest published stable SemVer release and verify the downloaded MSIX assets before publishing.
- Raise the minimum window width so the beta.2 footer can remain visible with the installed version and update details.
- Clarify release-preparer request scope and distinguish PR preparation from tag and GitHub release publication.

### Fixed

- Keep Settings open after choosing an option or resetting defaults, updating its checkmarks and colors immediately.
- Keep previously displayed battery fields visible as unavailable when their readings disappear while the battery remains listed.
- Keep menu-header hover highlighting from opening Settings before the user opens a menu.

## [1.1.0-beta.2] - 2026-12-22

### Added

- Added a single-line fixed footer with a larger font, the installed version, a green link only when a newer release
  is available, privilege context and Hardware Info's own CPU and private working-set memory readings,
  including explicit unavailable CPU-query status.
- Added optional x64 and ARM64 Microsoft Store MSIX packaging with a separate standard-user-only build; package generation waits for the reserved Store identity configuration.

### Changed

- Label the battery charge, capacity, retention, state, rate and time estimate in the window.
- Restrict automatic MSIX packaging to the highest published stable SemVer release and verify the downloaded MSIX assets before publishing.
- Raise the minimum window width so the beta.2 footer can remain visible with the installed version and update details.

### Fixed

- Keep previously displayed battery fields visible as unavailable when their readings disappear while the battery remains listed.
- Keep menu-header hover highlighting from opening Settings before the user opens a menu.

## [1.1.0-beta.1] - 2026-12-21

### Added

- Added left/right label alignment choices for window label/value rows, with right-aligned labels and vertically aligned colons. Left alignment remains the default and reset behavior.
- Expanded shared-library regression tests with mocked battery, storage and Surface hub I/O boundaries, including partial responses and OS errors.
- Drag-and-drop and keyboard controls for rearranging dashboard sections, with a hand cursor on the drag grip and the layout saved in the user's settings.

### Changed

- Open the Settings menu on hover as well as by click or keyboard.
- Stable release preparation now accumulates changes since the previous stable release, including intervening prereleases, and preserves their changelog history.
- Published stable releases are explicitly marked Latest; prereleases are not.
- The README distinguishes an unsigned-publisher warning from a malware or potentially unwanted software detection and advises investigation rather than bypassing a detection.

### Fixed

- Keep Settings open after choosing an option or resetting defaults, updating its checkmarks and colors immediately.
- Restored the beta.7 changelog heading and expanded the 1.0.0 notes to cover the full stable release, not only the last beta's changes.

## [1.0.0] - 2026-12-21

The first stable release includes the work from all 1.0.0 prereleases. The window and CLI require Windows 11 on x64 or ARM64.
Readings depend on Windows and firmware support; unavailable values are not guessed.

### Added

- A native window with a responsive dashboard, light and dark themes, per-monitor DPI scaling, scrolling, keyboard-accessible menus, and sampling that pauses when minimized.
- A terminal companion with text and JSON output. Shared processor, memory, mainboard, system, GPU and NPU information is available in both interfaces.
- Temperature readings from ACPI thermal zones and fan readings from ACPI. When supported and already elevated, the Surface Serial Hub fallback reads fan count and tachometer RPM only.
  Thermal-zone groupings reflect firmware names, not a guarantee of which component a zone measures.
- Processor specifications, topology, clocks, caches and supported instruction sets; memory specifications and use; and descriptive mainboard and BIOS information.
- Window cards for GPU and NPU adapter details and supported live metrics, disks and supported storage health fields, power and batteries, and active displays.
  Unsupported values remain unavailable; storage endurance used is an estimate, not a universal health rating.
- A This app card showing the application's CPU and private, shared and total memory use.
- Saved window preferences for refresh interval, temperature unit, theme, privilege mode, minimize destination, window placement and unavailable values.
  Unavailable values are hidden by default and can be shown with explanations in Settings.
- Administrator and standard-user modes with a coordinated restart, plus optional system-tray minimization and restoration.
- An opt-in startup release check, a manual About check, and deliberately activated links to the repository, release pages and author's website.
  The window never downloads or installs an update; the CLI remains offline.
- Privacy guardrails and tests for allowed APIs, imports and descriptive firmware fields, alongside release, CI, coverage and contributor guidance.

### Changed

- The window starts without waiting for the first sample, displays a collecting state, restores its saved placement and uses two dashboard columns when space permits.
- Values use Windows regional number formatting in the window and terminal; JSON numbers remain locale-independent.
- Release archives contain `Hardware Info.exe`, `Hardware Info CLI.exe`, the license and documentation for x64 and ARM64. Both executables include the application icon and version metadata.
- Windows release executables are unsigned; investigate any malware or potentially unwanted software detection rather than bypassing it.

### Fixed

- Improved privilege-switch failure handling, startup visibility, standard-user token and desktop handling, and restoration when tray registration fails or Explorer restarts.
- Corrected battery query inputs and refresh behavior, distinguished unreadable battery inventory from no battery, and kept About open while a manual release check completes.
- Corrected menu switching, dashboard scrolling, value alignment and grouping of display details. Surface fan labels distinguish individual fans.

### Security

- Hardware readings and identifying device data are not persisted or sent by the application. The optional GitHub check is off by default and sends no readings or installed version.
  A browser opened by a deliberate link activation makes its own request; see [Privacy](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/privacy.md).
- Privilege handoff is confined to launching this executable; release links are confined to approved destinations. No kernel drivers or vendor libraries are installed.

## [1.0.0-beta.7] - 2026-12-21

### Added

- **Settings > Show unavailable values**, off by default, restores grayed-out missing readings and explanations when enabled. The owner-requested display preference is saved locally as
  `ShowUnavailable`; no readings or device details are saved.

### Changed

- Add a small, DPI-scaled vertical gap between displays so each display's details form a distinct group.
- The window hides unavailable readings, not-detected components and cards with no visible values by default, without leaving layout gaps. Available zero readings remain visible.
  The choice applies immediately and survives privilege restarts; Reset to defaults hides unavailable values again. CLI output is unchanged.

### Fixed

- Keep About open during a manual release check and update its displayed result when the check finishes.
- Align the newer-version label with the installed version in About.

## [1.0.0-beta.6] - 2026-12-21

### Added

- A read-only Displays card showing Windows-reported active display count, desktop resolution, refresh rate and orientation. It also shows connection type, refreshes on display-configuration
  notifications, reports unavailable fields and query errors without guessing, and adds only the owner-approved `Win32_Devices_Display` feature; display data is not persisted.
- A window-only Storage card with per-disk capacity, Windows-reported drive and controller
  temperatures, selected NVMe health fields, and a dedicated hard-drive glyph. Unsupported or
  failed queries remain unavailable; endurance used is an estimate, not a universal health rating.
- Window-only DXCore GPU/NPU adapter classification and supported live memory, temperature and engine metrics. Unsupported values remain unavailable; the CLI output and privacy
  allowlists are unchanged.

### Changed

- Centralized additional focused Rust lint rules and expanded ARM64 CI cross-linting to test targets.
- The CLI release executable is named `Hardware Info CLI.exe` and embeds the same thermometer icon as the window executable.
- Release notes no longer add a duplicate h1 title because GitHub already displays the release title.
- Published GitHub release titles use only `v` followed by the version.

## [1.0.0-beta.5] - 2026-12-21

### Added

- A left-column **Power & Battery** card with every inserted battery Windows reports, charge state, capacity and cycle information from supported battery
  interfaces, and clearly labeled estimates only when Windows supplies reliable inputs. Charger wattage remains unavailable unless a supported source reports it.

### Changed

- About shows a green link to a newer release directly below the installed version instead of adding release details and a separate link at the bottom.
- Align battery detail labels with the other cards and clarify that the effect of Surface Smart Charging on reported full-charge capacity is unknown.
- Use Windows regional grouping and decimal separators for window and terminal text; JSON numbers remain locale-independent. This uses the owner-approved Windows globalization API.

### Fixed

- Refresh battery rows after sampling, pass the documented inputs to Windows battery queries, and distinguish an unreadable inventory from no battery.

## [1.0.0-beta.4] - 2026-12-21

### Changed

- Markdown lint enforces a 200-character line limit for prose and headings, while exempting tables, fenced code blocks and lines containing links.
- Release archives name the window executable `Hardware Info.exe` and embed the thermometer icon so Explorer can display it before the app is launched.
- Clarified the Copilot engineering priorities for security, privacy, performance, memory use and maintainable, testable code.
- Separated dashboard row preparation from the native window and removed unused in-memory release-check log entries.
- The right-column values in detail rows use a wider, consistent gap from their labels across the dashboard sections.
- The About menu makes the source repository clickable and no longer displays release-check log entries. Surface fan rows are named "Fan 1" and "Fan 2".
- The window opens without waiting for its first sensor sample, shows a collecting state, and reuses formatted dashboard rows between repaints. Additional readings may require scrolling after the
  initial window sizing.

## [1.0.0-beta.3] - 2026-12-20

### Added

- Repository-wide documentation guidance for source, tests, scripts and automation, plus a concise root README and dedicated user guide.
- Opt-in, one-shot GitHub release checks in the window, plus a manual About-menu check and validated release-page link. Stable releases are compared with local SemVer logic; prereleases are available
  only through a separate opt-in. Startup checks are disabled by default, and transient status/log data stays in memory.
- Informational, full-source Rust coverage reporting with a pinned Windows x64 LLVM toolchain, machine-readable CI artifact and positive/negative test guidance. Deterministic tests cover the window,
  menu, process meter, settings, tray registration rollback, thermal counter errors, and Surface hub discovery and read failures.
- Separate coverage totals for the shared Rust library, with fixtures for SMBIOS, ACPI fan and thermal counter responses and invalid topology records.
- Restores the window's last normal position and size after a move or resize, fitting it to available monitor work areas and current DPI. Reset to defaults clears the saved placement along with the
  other preferences.

### Changed

- Updated artifact actions to current Node.js 24 releases and documented checking the latest stable action versions and pinning their verified commit hashes.
- Menu headings switch on hover or Left/Right keys, and menus dismiss when the pointer leaves the connected menu surfaces.
- Aligned value columns across the System, Mainboard and BIOS, Fans, and This app cards, with left-aligned fan values, a little extra value inset, and a shared width-aware label column for narrower
  windows.
- GitHub builds distributable executables only in the tag-triggered release workflow, not on pull requests or merges to `main`.

## [1.0.0-beta.2] - 2026-12-20

### Added

- A manually selected release-preparation agent that drafts version and changelog updates for review without independently tagging or publishing.
- Graphics and neural-processing cards, with multiple display/compute accelerators, Windows-reported manufacturer, driver provider and version, and honest not-detected or unavailable states. The
  existing `gpus` and `npus` JSON name arrays remain unchanged; new `gpuDetails` and `npuDetails` objects add stable information without live vendor metrics or device-instance identifiers.
- SemVer prerelease tags such as `1.2.3-beta.1` use the release workflow and publish as GitHub prereleases without selecting Latest.
- A stable-tag release workflow that reuses CI, validates version-specific changelog notes and main-branch ancestry, builds and checks x64 and ARM64 archives, and publishes verified assets and
  checksums from a draft. ARM64 is cross-built, not executed on the hosted runner. See `docs/releases.md` for preparation, deliberate Latest handling and recovery.
- Windows version metadata on the console executable, matching the package version already embedded in the window executable.
- Immediate **Run as** switching between Administrator and Standard user using a coordinated self-restart. The original window remains open until the replacement executable and privilege token are
  verified and the replacement is ready; cancellation or failure leaves the original running. The handoff launches only this executable, uses the interactive shell token for a standard-user launch,
  and reads or writes preferences in the interactive user's profile without transferring credentials. `tests/privacy.rs` pins the process, token, shell and registry boundaries. This approved exception
  adds `ole32.dll` for COM initialization; no crates or network capabilities are added. A failed restart now saves the mode that remained active as the next-start preference, and reports a persistence
  failure. Its commit signal uses a UIPI-permitted system message without widening the message-filter allowance. Alternate-credential behavior remains unverified.
- Expanded privilege-handoff tests cover both modes, failure ordering, settings restoration, replacement cleanup and actionable diagnostics. Errors now retain the original cause alongside any rollback
  or cleanup failure.
- A pinned Markdown lint check for contributors and CI, including whitespace inside fenced examples.
- Read-only CI coverage for the mocked sync-main script tests.
- An **Author's website (opens browser)** link in About, opening exactly `https://www.simondoescloud.com` only when clicked or activated with Enter or Space. The owner approved this narrow
  privacy-policy exception: the browser receives no hardware readings, device details or settings from the app, but the website can see the browser's public IP and normal request metadata.
  `tests/privacy.rs` pins the destination, Shell call and activation path. No crate, feature or DLL allowlist was widened; the CLI remains offline.

### Changed

- The owner approved `dxgi.dll` and `dxcore.dll` in the window's import allowlist for future use; neither is used by this build. The CLI allowlist remains unchanged. See [Privacy](docs/privacy.md).
- Moved the Mainboard and BIOS card directly below System when details are available.
- Grouped the CPU, GPU and NPU cards together, spelling out their full names and using concise labels for unavailable readings. Firmware-name-grouped GPU/NPU thermal zones are not device-specific;
  clocks, utilization, memory, power and per-device fans remain unavailable from supported sources.
- Separated Rust unit-test modules from production source files, moved the automation test suite under `tests/automation/`, and documented test discovery and naming conventions.

### Fixed

- On startup, keep the initial window hidden while switching to the saved privilege mode, avoiding a flash of the wrong mode. If the handoff fails or UAC is cancelled, show the original window and its
  actionable error.
- Standard-user restarts inherit the caller's desktop and use the necessary token access. Token verification failures are distinguished from Windows launch errors. The full window handoff still needs
  interactive verification.

## [1.0.0-beta.1] - 2026-12-18

### Added

- Native Windows 11 window (x64 and ARM64) showing temperatures and fan speeds, with light/dark theme, per-monitor DPI scaling, scrolling, and sampling that pauses while minimized.
- `hardware-info-cli` terminal tool with text and `--json` output.
- Temperatures from the ACPI thermal-zone performance counters, requiring no administrator rights or driver.
- Fan speed from standard ACPI fan devices. When ACPI provides no RPM and a Surface Serial Hub is present, an elevated process can try a read-only tachometer query. Standard users see that running as
  Administrator may help. The window, CLI and JSON flag potentially stale firmware readings. No fan controls, new drivers, libraries or network access were added.
- Temperatures grouped under System, CPU, GPU and NPU in the window and in the terminal text, with a `group` field per sensor in `--json`. A zone is placed under CPU, GPU or NPU only when its firmware
  name says so; everything else is System. Windows does not report which component a zone measures.
- Privacy guardrails in `tests/privacy.rs`: crate allowlist, forbidden `windows-sys` features, forbidden source APIs and an import-table allowlist for both executables, with documentation in
  `docs/privacy.md`.
- Device make and model, GPU names and NPU names, shown in a new System card in the window and in the text and `--json` output of `hardware-info-cli`. They are read from the firmware registry key and
  the Windows `Display` and `ComputeAccelerator` device classes using libraries the app already imports, so the privacy allowlists are unchanged. A component Windows does not list is shown as "not
  detected", and firmware placeholder text is flagged as such.
- CI for Windows x64 (format, lint, test, build) and an ARM64 cross-build, and Dependabot with an eight-day cooldown.
- A "This app" card in the window showing Hardware Info's own CPU use (share of the whole machine) and its memory as three figures on one line, in the order Private / Shared / Total, all measured in
  RAM right now: private (only this app; what Task Manager shows as Memory), shared (Windows code other programs use too) and total (private plus shared), with a note explaining each. It reads only
  the program's own process through `kernel32.dll`, so the import allowlist and the privacy guarantees are unchanged.
- A **Settings** menu in the window: refresh interval (1, 2 or 5 seconds), temperature unit (Celsius or Fahrenheit), theme (match Windows, light or dark) and Reset to defaults. The choices are saved
  as five values (the three display choices plus the run-as and minimize-to choices below) under `HKEY_CURRENT_USER\Software\Hardware Info`, written only when a setting changes. `tests/privacy.rs` now
  confines every registry and file write to `src/ui/settings_store.rs`; no import allowlist was widened for this.
- An **About** item in the menu bar (click it, or press F1 or Alt+A) showing the program name, version, developer, the GitHub address of the source, the license and the privacy promise. Its facts come
  from the package manifest (the new `authors` field and the existing version, repository and license), so they cannot drift from the build. The address is text only because the program never opens
  links; no import or API was added for it.
- A **Run as** setting (Administrator by default, or Standard user), applied at the next start. With Administrator, a window that is not already elevated asks Windows, through the UAC prompt, to start
  an elevated copy of itself and then exits; if the prompt is declined it keeps running with the rights it has. The "This app" card gains a Privileges row. Elevation may enable Surface fan readings
  (see `docs/sensors.md`). The terminal tool does not elevate. The relaunch is unit-tested for its decision rule only; the UAC prompt itself has not been run on hardware. The x64 release executable
  grew by about 1.5 KB and ARM64 by about 1.5 KB, and the window now loads `shell32.dll`, which raised its working set by roughly 3 MB and its private memory by roughly 0.3 MB on the x64 machine.
- A **Minimize to** setting (Taskbar by default, or System tray). With System tray, minimizing hides the window and leaves one icon in the notification area: a click restores the window, and a right
  click offers Show Hardware Info and Exit. Sampling pauses as for any minimized window, the close button still exits, and if Windows rejects the icon the window stays minimized on the taskbar. If
  Explorer restarts, the icon is added again. The setting is saved as a fifth value, `MinimizeToTray` (0 or 1), and Reset to defaults removes it with the others. The icon's menu is the standard
  Windows menu, so it is not dark in the dark theme. See the README's verification status for the limits of the x64 checks.
- A program icon, used for the window, the taskbar and the tray: a white thermometer on a rounded blue square, drawn from shapes at the size Windows asks for (`src/ui/icon.rs`) rather than stored as a
  resource, so it adds no file and stays sharp at every display scale.
- **Processor**, **Memory** and **Mainboard and BIOS** details, in new cards in the window and as new sections in the terminal text and new `processor`, `memory` and `mainboard` keys in `--json`
  (existing keys are unchanged). The Processor card shows the vendor, family, model and stepping, cores and threads with their inferred classes, base, current, maximum and external clocks, L1, L2 and
  L3 caches and the instruction sets. The Memory card shows installed size, type, speed (in MT/s), the modules and memory in use. The Mainboard and BIOS card shows maker, model, version and BIOS
  vendor, version and date. The current clock and memory in use update live; the rest is read once. A value the machine does not supply is left out. Sources are Windows' processor topology, the
  firmware's SMBIOS table, the firmware registry key, `pdh.dll` counters and `GlobalMemoryStatusEx`, all through libraries the program already imports, so no crate, DLL or allowlist was added; see
  `docs/sensors.md`. The card layout and live updates add cost: the x64 window executable grew from 350,720 to 393,216 bytes, private memory was unchanged at about 5.5 MB, and idle CPU measured in
  cycles was about 20% higher on the x64 machine, with run-to-run spread as large as the difference. The ARM64 build compiles but has not been run.
- Privacy guards for the new readers in `tests/privacy.rs`: no source may name identifying data (serial numbers, asset tags, UUIDs, machine GUIDs, product IDs, computer or user names, MAC or physical
  addresses, adapter listings), only `src/lib/smbios.rs` may read the firmware table, and the SMBIOS parser may read only a pinned list of descriptive field offsets. The program never reads serial
  numbers, asset tags, unique IDs or the computer or user name; see `docs/privacy.md`.

### Changed

- After the first minimize to **System tray**, restoring the window keeps the icon. Clicking it again brings the window forward without changing its size. Switching to **Taskbar**, resetting settings
  or exiting removes the icon.
- The window executable identifies itself as **Hardware Info** in Windows file properties and taskbar settings. Its filename stays `hardware-info.exe`.
- The **This app** card uses the theme's blue accent for **Private** and its memory value, without changing the font weight.
- The minimum supported Rust version (`rust-version`) is now 1.89 (was 1.85), because CPU feature detection for AVX-VNNI and AVX-512 and the language features the new code uses need it. The pinned
  toolchain is unchanged at 1.91.0.
- The version is now `1.0.0-beta.1` (a pre-release; nothing was tagged or released), set in `Cargo.toml`, which remains the canonical version. The terminal tool's `--version` and the About menu report
  it.
- The Settings menu is now drawn by the app instead of by Windows, so the menu bar and its drop-down are dark when the window is dark (Windows draws its own menus light unless an app uses undocumented
  `uxtheme.dll` entry points, which would need a library loaded at run time and a new import the privacy rules forbid). The bar is taller (36 instead of about 20 pixels at 100% scale) and so are the
  menu rows. The three groups of choices now sit under headings in one drop-down instead of nested submenus, and F10 or Alt+S open it. Choices, saved values and behavior are otherwise unchanged. The
  release executable grew by about 8 KB (2.4%) on x64 and 6.5 KB (2.1%) on ARM64; no import was added. The drop-down is kept inside the work area of the monitor its window is on, so it opens next to
  its bar item on any monitor, not only the primary one.
- The window now opens centered on the primary screen instead of on the area above the taskbar, so with a taskbar along the bottom the gaps above and below are equal. It is moved only as far as needed
  to stay clear of the taskbar.
- The source tree is split by who needs the code: `src/lib/` for what the window and the terminal tool share, `src/ui/` for the window and `src/cli/` for the terminal tool, which can no longer depend
  on each other. Behavior, binary sizes and the privacy allowlists are unchanged.
- The centered dashboard now defaults to 1,080 logical pixels wide and the window uses up to 90% of the screen's usable height. The privacy and refresh footer is gone; About retains the privacy
  promise and Settings shows the refresh interval.
- The window no longer repeats the "Hardware Info" title inside its content (it stays in the title bar) and no longer shows a "Hottest" summary beside Temperatures. The terminal tool keeps its
  one-line "Hottest" summary.
- A temperature group with no identified sensor (typically CPU, GPU and NPU) is left out of the window and the terminal text instead of showing a "no sensor identified" line. The explanatory note
  remains. `--json` is unchanged.
- The Settings drop-down gained a **Minimize to** group, so it is taller. On a screen too short for it, its rows are squeezed (to at most 70% of their height) so the whole drop-down stays inside the
  monitor's work area instead of running off the bottom.
- The "No data at rest" privacy guarantee now reads "No sensor data at rest": readings and device details are still never written, and only local preferences are saved.
- The app installs no drivers and loads no vendor libraries. The existing administrator option can now enable a read-only Surface Serial Hub query. The process-launch policy still has only the UAC
  exception below.
- The dashboard uses two columns when wide and one when narrow. Multicolor SVG icons identify the cards. Hovering over a blue information icon opens its note without a click; moving away dismisses it.
  Keyboard access is unchanged. The artwork is compiled into the window and smoothed at the current display scale. Terminal output is unchanged.

### Fixed

- The dashboard no longer shows a nearly immovable scrollbar when only the blank margin below the last card or warning extends past the window.
- If Windows hides the tray icon, launching Hardware Info again with the same privileges restores the hidden window. Settings calls the option **System tray**. The icon accepts both mouse-button
  release and selection events.
- A tray window returns to the taskbar, still minimized, if Explorer cannot register its icon again. The icon is sized for the main display.
- Clicking Settings or About while the other menu is open switches directly to the selected menu instead of consuming the first click.

### Security

- Policy only: permit a future, off-by-default startup check for newer GitHub releases in the window, plus user-activated links to the source and release pages. The check may notify, never download or
  install. Neither the app nor its privacy allowlists changed. See [Privacy](docs/privacy.md).
- Owner-approved, narrow exception to "never launch another process": one `ShellExecuteW` call in `src/ui/elevation.rs` with the `runas` verb, this program's own path and no arguments. `shell32.dll`
  was added to the import allowlist for it, and `tests/privacy.rs` pins the call (exactly one, exact arguments, own path only) and rejects any other process launch or Shell API use. No library
  loading, driver, network access or new crate was added; see `docs/privacy.md`.
- A second, narrow use of the Shell API, for the **Minimize to** tray icon (requested by the owner as a feature; it widens the Shell API allowlist in `tests/privacy.rs`, so the owner should confirm
  it). `src/ui/tray.rs` may import only the names that add, set the version of and delete one notification-area icon (`Shell_NotifyIconW` with `NIM_ADD`, `NIM_SETVERSION` and `NIM_DELETE`), and the
  test pins that exact list, the four calls, the fixed "Hardware Info" tooltip and the absence of balloon notifications, which would carry text from the program to the shell. It also calls
  `ChangeWindowMessageFilterEx` once, for Explorer's `TaskbarCreated` broadcast only, so an elevated window hears it and can add its icon back; another test confines that. No DLL was added
  (`shell32.dll` and `user32.dll` were already imported, and the import allowlist is unchanged), nothing is launched, loaded or sent, and no other file may use the Shell API.
