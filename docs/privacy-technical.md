# Privacy engineering reference

This reference describes the implementation and enforcement behind the [privacy policy](privacy.md).

## Author website: approved browser handoff

The owner explicitly approved one fixed external website link in About: `https://www.simondoescloud.com`. Only clicking that URL or activating it with Enter or Space asks Windows to open the default
browser. Opening About, starting the app, sampling and changing settings never open it. There is no background request or destination probe, and no query, fragment, arguments, hardware readings,
device details or settings are passed to the browser.

The browser makes its own request. The website can see the public IP address, request time and normal browser request metadata; the browser may also use its own cookies. The app cannot control the
browser's subsequent behavior. This permission does not enable networking in the app, telemetry, release checks or any other URL. The CLI and shared library remain offline.

About's Privacy Policy command links to the policy. On deliberate activation, the separate `ShellExecuteW`
call in `src/ui/github_links.rs` opens `privacy.txt` beside the running executable when that file
exists. Otherwise it opens the fixed
`https://github.com/simonkurtz-MSFT/hardware-info/blob/v<CARGO_PKG_VERSION>/docs/privacy.md` page
for this build. The source-repository and author-website links also open only their fixed
destinations. No arguments or working directory are supplied, and failures are shown in a dialog.
The source guard pins the destinations, local path rule and explicit command activation. No crate,
Windows feature or DLL allowlist changed; `shell32.dll` was already used by elevation and the tray.
About's MIT License command opens the packaged `license.txt` beside the executable. In a development
build, it uses the checked-in `LICENSE` file instead. This path is local and is not sent to a browser.

## Approved release-check exception

The Settings menu offers **Off**, **Release** and **Pre-release**. Off is the default, and neither
startup nor manual checks run while Off is selected. Selecting Release or Pre-release enables checks
for that channel; the selection takes effect at the next startup. When enabled, users may also start
a check manually from About. Each request is an anonymous HTTPS `GET` to
`https://api.github.com/repos/simonkurtz-MSFT/hardware-info/releases` with a fixed, version-free
User-Agent, no body, query parameters, credentials or cookies, and redirects disabled. Time and
response size are bounded. The CLI stays offline. GitHub necessarily receives the public IP address,
request time and normal HTTP metadata.

The app sends no readings, hardware details, identifiers, credentials or installed version. It
compares only tags matching the selected channel locally and may show a newer matching tag and a
validated release-page link. It never downloads or installs a release. Only the selected mode is
saved; check results and logs remain in memory and disappear when the window closes.

Separately, you may choose to open the source repository or a release page in your default browser. Opening a link does not enable checks. The browser makes its own request and may use its normal
cookies or signed-in GitHub session.

## Local clipboard copy

Each visible dashboard section has a copy icon button immediately left of its drag handle. It writes
that section's currently visible values as plain Unicode text to the Windows clipboard; collapsed
sections copy only their heading. Values hidden by **Show unavailable values** are omitted, and
explicitly shown unavailable placeholders are copied as displayed. The app does not read the
clipboard, save the copied text, or send it anywhere. The text remains in the Windows clipboard until
replaced or cleared. Pasting or otherwise sharing it is your choice; Windows clipboard history,
synchronization, or other clipboard managers may apply their own configured behavior.

## Guarantees

The current build provides the following guarantees:

- **The app does not transmit sensor data.** The opt-in release check sends only an anonymous fixed-host, fixed-path HTTPS request; it never sends readings, hardware details or the installed version.
  Telemetry, crash reporting, accounts and licensing remain disabled.
- **No code loading; narrow launch exceptions.** It never loads libraries at run time. The window may start **itself** through the UAC prompt or with the interactive shell's standard-user token when
  switching Run as modes (see [Administrator elevation](#administrator-elevation)). It may also open
  only the explicitly selected About destinations described above: the author website, source
  repository, release page, or local/versioned privacy policy. No other document or URL may be opened.
- **No app-owned sensor data at rest.** Readings, device details and history are never saved by the app; closing the window discards them. Optional low/high tracking is in-memory only and is cleared
  when disabled or when the window closes. Copy writes only the values you request to the Windows
  clipboard, where Windows or another clipboard manager may apply its configured history or synchronization behavior. The window saves only local preferences (see [What it writes](#what-it-writes)).
  No files are written.
- **No identifying data.** The Processor, Memory and Mainboard details are descriptive only. The program never reads serial numbers, asset tags, unique IDs, MAC addresses or the computer or user name
  (see [Identifying data is never read](#identifying-data-is-never-read)).
- **No added drivers or vendor libraries.** The app installs nothing. With administrator rights it can query the existing Microsoft Surface Serial Hub driver for fan readings. It cannot set fan speeds
  or thermal policy. See [Administrator elevation](#administrator-elevation).
- **Display settings stay local and read-only.** The window queries active display paths, the Windows GDI source name and descriptive target-name fields only. It does not read monitor serial numbers,
  asset tags, monitor device paths or other identifying data, change display settings, or save the results.

## What it reads

| Source                                                                                                                                                      | Used for                                                                                    |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| Performance counters `\Thermal Zone Information(*)` (via `pdh.dll`, local machine only)                                                                     | Temperatures                                                                                |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0` (read)                                                                                       | CPU name                                                                                    |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS` (read)                                                                                                     | Device make and model                                                                       |
| Device enumeration of the `Display` and `ComputeAccelerator` classes (`setupapi.dll`, read-only names, description, manufacturer, provider and version)     | GPU and NPU names and stable driver details                                                 |
| Registry `HKCU\...\Themes\Personalize\AppsUseLightTheme` (read)                                                                                             | Light or dark window                                                                        |
| Registry `HKCU\Software\Hardware Info` (read, see [What it writes](#what-it-writes))                                                                        | Your saved display settings                                                                 |
| Device enumeration of ACPI fan devices (`setupapi.dll`) and a read-only `_FST` status call                                                                  | Fan speed                                                                                   |
| Installed Microsoft Surface Serial Hub, read-only when elevated and ACPI provides no RPM                                                                    | Fan count and firmware-reported tachometer RPM                                              |
| `GetNativeSystemInfo`, `GetActiveProcessorCount`                                                                                                            | Architecture and processor count                                                            |
| `GetLocaleInfoEx` (`kernel32.dll`): number grouping, thousands separator and decimal separator only                                                         | Localized window and terminal text; JSON remains locale-independent                         |
| `GetProcessTimes` and `K32GetProcessMemoryInfo` on the program's own process handle (`kernel32.dll`)                                                        | The "This app" card: this program's CPU and memory use.                                     |
| `OpenProcessToken` and `GetTokenInformation` on this process (`advapi32.dll`)                                                                               | Its privilege state and whether the Surface fan reader may open the hub.                    |
| `GetShellWindow`, `GetWindowThreadProcessId`, and query-only `OpenProcess` (`user32.dll`, `kernel32.dll`)                                                   | Locate the interactive shell process to obtain its token when starting as Standard user.    |
| `OpenProcessToken`, `DuplicateTokenEx` and `GetTokenInformation` on the shell or launched child (`advapi32.dll`)                                            | Duplicate the interactive user's tokens and verify the replacement's privilege level.       |
| `QueryFullProcessImageNameW` and `GetProcessId` on the launched child (`kernel32.dll`)                                                                      | Verify the replacement is this executable before committing the restart.                    |
| `RegOpenCurrentUser` while impersonating the interactive user's token (`advapi32.dll`)                                                                      | Read or write the intended user's saved window preferences.                                 |
| Registry `...\CentralProcessor\0` values `VendorIdentifier`, `Identifier` and `~MHz` (read)                                                                 | Processor card: vendor, family/model/stepping and base clock                                |
| Registry `...\System\BIOS` values `BaseBoardManufacturer`, `BaseBoardProduct`, `BaseBoardVersion`, `BIOSVendor`, `BIOSVersion` and `BIOSReleaseDate` (read) | Mainboard and BIOS card                                                                     |
| `GetLogicalProcessorInformationEx` (`kernel32.dll`)                                                                                                         | Processor card: core and thread counts, core classes and cache sizes                        |
| `GetSystemFirmwareTable` with the `RSMB` provider (`kernel32.dll`), filtered as described below                                                             | Processor card: maximum and external clock. Memory card: module size, type, speed and part. |
| Performance counters `\Processor Information(_Total)\Processor Frequency` and `% Processor Performance` (`pdh.dll`)                                         | Processor card: current clock                                                               |
| `GlobalMemoryStatusEx` (`kernel32.dll`)                                                                                                                     | Memory card: memory in use                                                                  |
| Battery-class ports (`setupapi.dll`) and read-only battery-tag/status IOCTLs (`kernel32.dll`)                                                               | Power & Battery card: local charge, capacity and state; serial and unique IDs are not read  |
| Disk interfaces and fixed read-only storage queries (`setupapi.dll`, `kernel32.dll`)                                                                        | Window-only storage inventory, capacity, temperatures and selected NVMe health              |
| CPU feature checks (`is_x86_feature_detected!` on x64, `is_aarch64_feature_detected!` on ARM64)                                                             | Processor card: instruction sets                                                            |
| `GetDisplayConfigBufferSizes`, `QueryDisplayConfig` and `DisplayConfigGetDeviceInfo` (`user32.dll`)                                                         | Active display settings and descriptive manufacturer/model names                            |

The storage reader uses `GUID_DEVINTERFACE_DISK`, `IOCTL_DISK_GET_LENGTH_INFO` and fixed
`IOCTL_STORAGE_QUERY_PROPERTY` requests only. It opens disks read-only, does not request unique device
fields, and discards device paths after enumeration.
The window also uses `dxcore.dll` to classify GPU/NPU adapters and read supported aggregate adapter properties and live states. It does not read adapter identifiers or query process-specific state.
The CLI does not use DXCore; its graphics names and detail fields remain unchanged.

## Identifying data is never read

A system-information tool is only as private as what it chooses to look at. The firmware's SMBIOS table also contains the machine's serial number, asset tags and a unique ID, none of which this
program wants. The rules:

- **Allowlisted fields only.** The raw table is read into memory, and `src/lib/smbios.rs` picks out a fixed list of descriptive fields by offset: from each processor record the external and maximum
  clock, and from each memory device record its size, type, speeds, form factor, slot locator, manufacturer and part number. Everything else in the table is never parsed, and the buffer is dropped as
  soon as parsing ends. Nothing in it is written, printed or exported.
- **No serial numbers, asset tags, unique IDs, MAC addresses, or computer, user or domain names.** The program does not ask for them from SMBIOS, the registry, WMI or the network stack. The registry
  values it reads are the ones named above and nothing else.
- **Local adapter hardware only.** `src/lib/network.rs` uses SetupAPI to read present physical network-device
  descriptions and Bluetooth radio descriptions. It reads only device description, friendly name, manufacturer,
  bus enumerator and, to exclude Bluetooth peripherals, the Bluetooth driver service. These are not retained
  beyond the in-memory report; the service is not displayed. No connection state, network name, address,
  interface identifier, hardware identifier, history or nearby/paired peripheral data is requested. Network
  stack APIs remain prohibited, and the window, CLI and shared library remain offline.
- **No new code paths off the machine.** The adapter inventory adds no crate, imported DLL, process or file.
  It reuses the already allowed SetupAPI import and does not enable networking APIs.
- Storage refreshes reuse the existing `setupapi.dll` and `kernel32.dll` import allowlists and fixed read-only requests. They do not add a Windows feature, DLL, dependency or CLI collection path.

The owner approved the `Win32_Globalization` feature and `GetLocaleInfoEx` for local number formatting. Only the three number-format fields above are read; no locale name or user identity is
requested. The window reads them under the interactive user's existing impersonation scope. `tests/privacy.rs` confines the call and its requested fields. This adds no crate, DLL, network access or
persistence.

The owner approved `Win32_Devices_Display` for the display card. The window uses active-path source dimensions, refresh rate, rotation, output technology, the sanitized `DISPLAY<n>` GDI source name,
the EDID manufacturer code and the monitor-friendly name. It does not request monitor serials, asset tags or monitor device paths. The card refreshes after Windows sends `WM_DISPLAYCHANGE`. API
errors are shown as unavailable with the Windows error code. This adds no crate, DLL, network access or persistence; `tests/privacy.rs` pins the feature and confines these APIs to the window.

## Administrator elevation

The **Settings > Run as** choice is Administrator by default and switches modes immediately. This owner-approved exception allows a coordinated restart so sensor access follows the selected privilege
mode. `src/ui/elevation.rs` is the only process/token handoff module:

1. The original window stays open while a worker starts the same executable. At startup the original window stays hidden during this handoff; it is shown if the handoff fails or is cancelled.
   Switching modes in an already open window leaves it visible until the replacement is ready, then hides it before the replacement is shown.
   For Administrator, it calls `ShellExecuteExW` once with the `runas` verb and a generated numeric
   settings payload; Windows owns the consent or credential prompt. For Standard user, it duplicates the token of the interactive shell process and calls `CreateProcessWithTokenW` for this executable.
   The child inherits the caller's desktop; Windows grants the token's user access to the inherited window station and desktop. The app does not set those permissions itself. The duplicate primary
   token includes default- and session-adjustment access needed by Windows to create the process; the app does not itself change the token's defaults or session. It never accepts a target executable
   path or credentials from the user or command line.
2. The parent queries the child it started, verifies its image path is this executable and checks the actual token's elevation state. The replacement creates its window hidden. After those checks, the
   parent saves the requested preferences for the interactive desktop user's profile, hides its own window and signals the child to show its window; the parent waits for it to appear before closing.
3. If UAC is cancelled, startup times out, the child exits, verification fails or the settings cannot be saved, the original stays open and reports the failure. A hidden uncommitted child has a
   watchdog; the parent closes it and attempts to restore the original saved preferences on handoff failure. If cleanup fails, the original may remain hidden to prevent duplicate visible windows.
   Cleanup and rollback failures are reported along with the original failure.

The window holds a session-local named mutex for its version, without acquiring it, as a lifetime reservation. The replacement opens the same marker before the parent releases it.
Its access control grants only synchronization access to other processes; it contains no readings, settings, account names or device information. The CLI does not use this marker.
Tray recovery checks an in-memory version property before sending its existing pointer-free recovery message.

The handoff does not read or transfer credentials, sensor readings, device details or identifying data. It queries only two other processes: the Windows shell process that owns the interactive
desktop, opened with query-only access to obtain its token, and the replacement, queried only to verify its image and privilege token. Both the UAC shell launch and token-based standard-user launch
start only this executable. Neither path opens a URL or document, loads a library or driver, or sends data anywhere. The exact process and token APIs, launch targets and settings-profile access are
pinned by `tests/privacy.rs`. `shell32.dll` is needed for UAC; `ole32.dll` is used only to initialize COM before the UAC Shell call.

Settings are read and written in the interactive desktop user's profile, even when UAC was approved with another administrator account. The implementation impersonates the shell token and calls
`RegOpenCurrentUser`; it does not inspect account names or IDs or open another hive by path. Choosing Standard user returns the window to the interactive desktop user's standard token. The terminal
tool never elevates itself.

When ACPI provides no RPM, either executable can query a single existing Microsoft Surface Serial Hub (`ACPI\MSHW0084`) if its process token is elevated. The
[Surface fan reader](sensors.md#surface-serial-hub) requests only `GENERIC_READ`, never write access. The hub uses a general command interface, so read access alone is not the safety boundary: the
only requests in this app are fixed, payload-free fan count and tachometer queries. There are no fan controls, firmware writes, vendor DLLs or new drivers. Device paths are used locally to open the
interface, never displayed or saved. The privacy tests pin the device access and allowed requests; this sensor fallback adds no crate or DLL.

## System tray icon

The **Settings > Minimize to** choice (Taskbar by default) can send a minimized window to the notification area instead. It is purely visual and local. The window uses `src/ui/tray.rs` as follows:

1. Asks Explorer, through `Shell_NotifyIconW`, to add one icon (add, then set the modern message format), with a fixed tooltip, "Hardware Info". Explorer sends clicks on it back to this program's own
   window as ordinary window messages.
2. Keeps the same icon after restoring the window. Switching to Taskbar, resetting settings or exiting removes it.
3. Shows a small standard Windows menu (Show Hardware Info, Exit) on a right click.
4. Lets Explorer's "taskbar was re-created" broadcast reach an elevated window (one `ChangeWindowMessageFilterEx` call, for that one message), so the icon can be added back if Explorer restarts.

If Windows hides the icon, launching the window again can restore it. After any elevation decision and before sampling, `src/ui/window.rs` looks only for windows with Hardware Info's exact class and
title on the current desktop. Only a hidden, minimized match receives a local restore request, with the new instance's elevation flag and no sensor or device data. The receiver restores only a tray
window with matching privileges. `tests/privacy.rs` pins the window lookup and message payload. The tray-recovery path itself opens no process, installs no new message filter and reads or changes no
Explorer preferences.

It never shows balloon or toast notifications, which would hand text from the program to the shell; never registers a persistent identity for the icon; and launches, opens, loads and sends nothing.
`shell32.dll` and `user32.dll` were already imported (for the elevation relaunch and the window), so the import allowlist did not change; the checks below confine the Shell API to the handful of names
the tray needs, in that one file. This use was added at the owner's request for a minimize-to-tray feature.

## What it writes

Only the window's settings: normally when you change one in the **Settings** menu, and also an attempt to save the active run-as mode after a failed privilege restart so the next start uses the mode
that actually remained active. These values are under `HKEY_CURRENT_USER\Software\Hardware Info` in the interactive desktop user's profile. The process uses the shell token to select that
profile when it is elevated; when running unelevated without a shell token it uses its own profile.

| Value                | Meaning                                                         |
| -------------------- | --------------------------------------------------------------- |
| `RefreshSeconds`     | How often sensors are read: 1, 2 or 5                           |
| `TemperatureUnit`    | 0 for Celsius, 1 for Fahrenheit                                 |
| `Theme`              | 0 to match Windows, 1 for light, 2 for dark                     |
| `RunAsAdministrator` | 1 to ask for administrator rights at start (default), 0 for not |
| `MinimizeToTray`     | 0 to minimize to the taskbar (default), 1 for the system tray   |
| `ShowUnavailable`    | 0 hides unavailable values (default), 1 shows placeholders      |
| `SectionLayout`      | Bounded section IDs, order, columns and collapsed states        |
| `LabelAlignment`     | 0 for left-aligned labels (default), 1 for right-aligned labels |
| `WindowLeft`         | Left edge of the last normal window rectangle, in screen pixels |
| `WindowTop`          | Top edge of the last normal window rectangle, in screen pixels  |
| `WindowWidth`        | Width of the last normal window rectangle, in screen pixels     |
| `WindowHeight`       | Height of the last normal window rectangle, in screen pixels    |
| `WindowDpi`          | DPI scale used to interpret the saved window size               |

The owner requested the `ShowUnavailable` preference in [issue #77](https://github.com/simonkurtz-MSFT/hardware-info/issues/77).
Only `1` enables it; missing, unreadable, invalid and reset values mean off. This extends settings persistence only, not hardware-data access, network access or DLL permissions.

The owner requested label alignment in [issue #61](https://github.com/simonkurtz-MSFT/hardware-info/issues/61).
Only `0` and `1` select valid modes; missing, unreadable or invalid values fall back to left alignment. Reset to defaults restores left alignment.

Saved values are preferences only, never readings or anything about the machine. Only that user's own
registry hive is touched. The section layout contains fixed application section IDs and column
choices, not sensor data or user-provided text. Window placement stores only the normal rectangle and
its scale; it does not store monitor names, identifiers or display details. It is written after a completed
move or resize, not during interactive dragging. Minimized, tray-hidden and maximized bounds are not
saved. On startup, the rectangle is fitted to a currently available monitor's work area and scaled
uniformly for the current DPI. If the rectangle or display information is missing or invalid, the existing
centered, content-sized placement is used. After a failed privilege restart, the app attempts to preserve the other preferences while recording the still-active mode. **Settings > Reset to defaults**
deletes the key, and deleting `Software\Hardware Info` yourself does the same. An unreadable or unknown value falls back to its default. If the registry cannot be written, the window stays open and
reports that its preferences may not be remembered. Reset clears saved placement too; the next launch uses the safe default unless the user moves or resizes the window again. The terminal tool ignores
these preferences and reads and writes nothing.

## How it is enforced

`tests/privacy.rs` runs with every `cargo test` and in CI. It fails when:

1. `Cargo.lock` contains any crate other than `hardware-info`, `windows-sys` and `windows-link`.
2. `Cargo.toml` enables an unapproved `windows-sys` feature for networking or cryptography. The approved WinHTTP feature is confined to the release checker.
3. Source code under `src/` uses an unapproved network, process-launching or dynamic-loading API. WinHTTP is confined to `src/ui/release_check.rs` for opt-in release checks.
   The handoff exceptions are confined to `src/ui/elevation.rs`: one `ShellExecuteExW` call with the `runas` verb,
   this program's own path and generated numeric settings arguments; and one `CreateProcessWithTokenW` call using the interactive shell token and this program's own path. Separate checks pin the child
   image/token verification, query-only shell process access, bounded cleanup, and settings-store impersonation plus `RegOpenCurrentUser`. Pinned `ShellExecuteW` calls in
   `src/ui/github_links.rs` may open only the fixed author website, source repository, validated release page, or local/versioned privacy policy with `open`, no arguments and explicit
   command activation.
   The only other use of the Shell API allowed is the fixed list of names
   `src/ui/tray.rs` imports (add, set the version of and delete one notification-area icon); a third test pins that list, the four `Shell_NotifyIconW` calls, the tooltip and the absence of balloon
   notifications, and a fourth confines `ChangeWindowMessageFilterEx` to one call for the taskbar-created message. Any other use of the Shell API, anywhere, fails.
4. Either built executable imports any DLL outside a short allowlist of core Windows libraries (which includes `shell32.dll` for the elevation handoff, tray icon and explicit About links,
   and `ole32.dll` for COM initialization before UAC). The owner-approved `dxcore.dll` import is used only by the window; `dxgi.dll` remains unused, and the CLI imports neither graphics DLL. Network
   libraries such as `ws2_32.dll` or `wininet.dll` remain rejected even if the source scan missed them. `winhttp.dll` is allowed only in the window for release checks.
5. Any source file other than `src/ui/settings_store.rs` uses a registry-write or file-write API, or `settings_store.rs` changes its key, touches another registry hive or uses the file system.
6. Any source file reads identifying data or network addresses. Adapter enumeration is confined to
   `src/lib/network.rs`; `tests/privacy.rs` pins its SetupAPI calls and the descriptive properties it requests.
7. Any file other than `src/lib/smbios.rs` reads the firmware table.
8. The SMBIOS parser reads any field other than a pinned list of offsets (the fields named in [Identifying data is never read](#identifying-data-is-never-read)). A new read, for example of the serial
   number, fails until the owner approves it.
9. The read-only fan device open, the allowed Surface command frames or their `DeviceIoControl` call site change.

These guards were exercised with a deliberate violation (a UDP socket): both the source scan and the import check failed, as intended. The write guard (item 5) was exercised the same way with a
registry-write call in another file, and failed as intended. The current handoff pins assert the launch APIs, generated arguments, this executable's path, token verification, and API confinement; they
have not been separately mutation-tested. The identity-data guard (item 6) and the SMBIOS offset pin (item 8) were exercised by adding a serial-number token to a source file and an extra field read to
the parser; both failed as intended. The tray guards were exercised by importing a balloon-notification flag in `tray.rs`, importing a Shell name in `window.rs` and adding a second message-filter
call; all three failed as intended. The author-website guard was exercised by adding an unapproved query to the fixed destination; it failed as intended, without launching a browser. The
privilege-handoff source pins also assert the exact launch APIs, process/token checks, generated arguments, settings impersonation and profile-opening calls.

The window's clipboard writer is confined to `src/ui/window.rs` and uses only the standard Windows
clipboard and movable global-memory APIs. `tests/privacy.rs` pins those API call sites and verifies
that the app does not read clipboard contents; this adds no crate, DLL, network request, persistence
or CLI collection path.

Adding an entry to any API or data allowlist is a privacy decision that requires the owner's explicit approval,
a note on this page and a changelog entry.

## Verify it yourself

With the window running:

```powershell
$p = Get-Process "Hardware Info"
Get-NetTCPConnection -OwningProcess $p.Id -ErrorAction SilentlyContinue   # expect nothing
Get-NetUDPEndpoint   -OwningProcess $p.Id -ErrorAction SilentlyContinue   # expect nothing
```

List an executable's imported libraries (Visual Studio Build Tools provide `dumpbin`):

```powershell
dumpbin /imports target\release\hardware-info.exe
```

Expect only `kernel32`, `user32`, `gdi32`, `advapi32`, `pdh`, `setupapi`, `dwmapi`, `ntdll`, `shell32` (elevation, tray and the author-website handoff), `ole32` (COM initialization before UAC),
`dxcore.dll` (window-only adapter telemetry), and `api-ms-win-core-*`. The window's allowlist also permits `dxgi.dll`, which the current build does not use. The CLI imports
neither graphics DLL. This permission does not change the prohibitions on dynamic library loading or reading identifying data.

See exactly what the program has saved (nothing until you change a setting, and nothing at all after **Settings > Reset to defaults**):

```powershell
reg query "HKCU\Software\Hardware Info"
```

For defense in depth you can also block the program with Windows Firewall (requires an elevated prompt):

```powershell
New-NetFirewallRule -DisplayName "Block Hardware Info" -Direction Outbound `
  -Program "C:\path\to\hardware-info.exe" -Action Block
```

The app behaves identically with the rule in place. Opening the author website hands it to a separate browser process, which this firewall rule does not block.

## What these checks do not prove

They describe this program's own code and dependencies. They cannot vouch for Windows components it calls, such as `pdh.dll` and `setupapi.dll`, and they are not a substitute for reading the source,
which is small. The firmware-table guards pin which fields the parser reads; they cannot show what the firmware stored in those fields, and a maker could put anything in a descriptive string. A
release build you did not compile yourself should be verified with the commands above.
