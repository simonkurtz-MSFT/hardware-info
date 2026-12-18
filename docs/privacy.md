# Privacy

Hardware Info is designed so that nothing it reads can leave your computer.
This page states the guarantees, how they are enforced, and how to check them
yourself without trusting this document.

## Author website: approved browser handoff

The owner explicitly approved one fixed external website link in About:
`https://www.simondoescloud.com`. Only clicking that URL or activating it with
Enter or Space asks Windows to open the default browser. Opening About, starting
the app, sampling and changing settings never open it. There is no background
request or destination probe, and no query, fragment, arguments, hardware
readings, device details or settings are passed to the browser.

The browser makes its own request. The website can see the public IP address,
request time and normal browser request metadata; the browser may also use its
own cookies. The app cannot control the browser's subsequent behavior. This
permission does not enable networking in the app, telemetry, release checks or
any other URL. The CLI and shared library remain offline.

The separate `ShellExecuteW` call in `src/ui/github_links.rs` uses only `open`,
the fixed HTTPS destination and no arguments or working directory. Failure is
shown in a dialog rather than silently ignored. The source guard permits this
one file and pins its destination, arguments and command activation path.
No crate, Windows feature or DLL allowlist changed; `shell32.dll` was already
used by elevation and the tray. The source repository address stays plain text.

## Approved exception for a future version

**Not implemented in the current build.** The [repository instructions](../.github/copilot-instructions.md#github-release-check-and-links)
permit a window setting to check GitHub releases at startup. It must be off
by default and after reset. Only an explicit opt-in permits one anonymous
HTTPS request at startup to this repository's releases API. The CLI stays
offline. GitHub can see the public IP address, request time and HTTP headers.
The app must not send readings, hardware details, identifiers, credentials or
the installed version. It compares versions locally and may notify you of a
newer release, never download or install it. Only the preference may be saved.

Separately, you may choose to open the source repository or a release page in
your default browser. Opening a link does not enable checks. The browser makes
its own request and may use its normal cookies or signed-in GitHub session.

## Guarantees

The current build provides the following guarantees:

- **No network access.** No sockets, HTTP, DNS, update checks, telemetry, crash
  reporting, accounts or licensing. The program does not even link a networking
  library.
- **No code loading; two narrow launch exceptions.** It never loads libraries
  at run time. It may start **itself**, elevated, when the Run as setting asks for
  administrator rights (see [Administrator elevation](#administrator-elevation)),
  or explicitly hand the fixed author website to the default browser as described
  above. No other program, document or URL may be launched.
- **No sensor data at rest.** Readings, device details and history are never
  written anywhere, and closing the window discards them. The one thing saved is
  your five settings (see [What it writes](#what-it-writes)). No files are
  written.
- **No identifying data.** The Processor, Memory and Mainboard details are
  descriptive only. The program never reads serial numbers, asset tags, unique
  IDs, MAC addresses or the computer or user name (see
  [Identifying data is never read](#identifying-data-is-never-read)).
- **No added drivers or vendor libraries.** The app installs nothing. With
  administrator rights it can query the existing Microsoft Surface Serial Hub
  driver for fan readings. It cannot set fan speeds or thermal policy. See
  [Administrator elevation](#administrator-elevation).

## What it reads

| Source                                                                                                                                                      | Used for                                                                                         |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Performance counters `\Thermal Zone Information(*)` (via `pdh.dll`, local machine only)                                                                     | Temperatures                                                                                     |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0` (read)                                                                                       | CPU name                                                                                         |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS` (read)                                                                                                     | Device make and model                                                                            |
| Device enumeration of the `Display` and `ComputeAccelerator` classes (`setupapi.dll`, read-only names)                                                      | GPU and NPU names                                                                                |
| Registry `HKCU\...\Themes\Personalize\AppsUseLightTheme` (read)                                                                                             | Light or dark window                                                                             |
| Registry `HKCU\Software\Hardware Info` (read, see [What it writes](#what-it-writes))                                                                        | Your saved display settings                                                                      |
| Device enumeration of ACPI fan devices (`setupapi.dll`) and a read-only `_FST` status call                                                                  | Fan speed                                                                                        |
| Installed Microsoft Surface Serial Hub, read-only when elevated and ACPI provides no RPM                                                                    | Fan count and firmware-reported tachometer RPM                                                   |
| `GetNativeSystemInfo`, `GetActiveProcessorCount`                                                                                                            | Architecture and processor count                                                                 |
| `GetProcessTimes` and `K32GetProcessMemoryInfo` on the program's own process handle (`kernel32.dll`)                                                        | The "This app" card: this program's CPU and memory use. No other process is opened or inspected. |
| `OpenProcessToken` and `GetTokenInformation` on the program's own process (`advapi32.dll`)                                                                  | Privileges, UAC at startup and whether the Surface fan reader may open the hub.                  |
| Registry `...\CentralProcessor\0` values `VendorIdentifier`, `Identifier` and `~MHz` (read)                                                                 | Processor card: vendor, family/model/stepping and base clock                                     |
| Registry `...\System\BIOS` values `BaseBoardManufacturer`, `BaseBoardProduct`, `BaseBoardVersion`, `BIOSVendor`, `BIOSVersion` and `BIOSReleaseDate` (read) | Mainboard and BIOS card                                                                          |
| `GetLogicalProcessorInformationEx` (`kernel32.dll`)                                                                                                         | Processor card: core and thread counts, core classes and cache sizes                             |
| `GetSystemFirmwareTable` with the `RSMB` provider (`kernel32.dll`), filtered as described below                                                             | Processor card: maximum and external clock. Memory card: module size, type, speed and part.      |
| Performance counters `\Processor Information(_Total)\Processor Frequency` and `% Processor Performance` (`pdh.dll`)                                         | Processor card: current clock                                                                    |
| `GlobalMemoryStatusEx` (`kernel32.dll`)                                                                                                                     | Memory card: memory in use                                                                       |
| CPU feature checks (`is_x86_feature_detected!` on x64, `is_aarch64_feature_detected!` on ARM64)                                                             | Processor card: instruction sets                                                                 |

## Identifying data is never read

A system-information tool is only as private as what it chooses to look at. The
firmware's SMBIOS table also contains the machine's serial number, asset tags and
a unique ID, none of which this program wants. The rules:

- **Allowlisted fields only.** The raw table is read into memory, and
  `src/lib/smbios.rs` picks out a fixed list of descriptive fields by offset:
  from each processor record the external and maximum clock, and from each memory
  device record its size, type, speeds, form factor, slot locator, manufacturer
  and part number. Everything else in the table is never parsed, and the buffer
  is dropped as soon as parsing ends. Nothing in it is written, printed or
  exported.
- **No serial numbers, asset tags, unique IDs, MAC addresses, or computer, user or
  domain names.** The program does not ask for them from SMBIOS, the registry,
  WMI or the network stack. The registry values it reads are the ones named
  above and nothing else.
- **No new code paths off the machine.** Nothing here adds a crate, an imported
  DLL, a process or a file. The new readers use `kernel32`, `advapi32` and
  `pdh`, which were already on the import allowlist.

## Administrator elevation

The **Settings > Run as** choice (Administrator by default, applied at the next
start) is the self-relaunch exception, approved by the owner for the sake of
future sensor access that needs administrator rights. When
it is Administrator and the window is not already elevated, startup does exactly
this, in `src/ui/elevation.rs`:

1. Reads the path of its own executable (`GetModuleFileNameW`).
2. Calls `ShellExecuteW` once, with the `runas` verb, that path and **no
   arguments**. Windows shows its UAC prompt. If you approve, an elevated copy
   of this same program starts and the first copy exits. If you decline, the
   first copy keeps running with the rights it has.

This elevation path launches nothing else, opens no URL or document, loads no
library or driver, and sends nothing anywhere. The relaunch is skipped when the window is
already elevated (which also prevents a loop) and when Windows will not say
whether it is. This is also why `shell32.dll` appears in the import list below.
Choosing **Standard user** removes the prompt entirely. As a standard user,
approving the prompt means entering an administrator's credentials, and the
window then runs as that account, with that account's saved settings.

When ACPI provides no RPM, either executable can query a single existing
Microsoft Surface Serial Hub (`ACPI\MSHW0084`) if its process token is elevated.
The [Surface fan reader](sensors.md#surface-serial-hub) requests only `GENERIC_READ`,
never write access. The hub uses a general command interface, so read access
alone is not the safety boundary: the only requests in this app are fixed,
payload-free fan count and tachometer queries. There are no fan controls,
firmware writes, vendor DLLs or new drivers. Device paths are used locally to
open the interface, never displayed or saved. The privacy tests pin the device
access and allowed requests; the crate and DLL allowlists are unchanged.

## System tray icon

The **Settings > Minimize to** choice (Taskbar by default) can send a minimized
window to the notification area instead. It is purely visual and local.
The window uses `src/ui/tray.rs` as follows:

1. Asks Explorer, through `Shell_NotifyIconW`, to add one icon (add, then set the
   modern message format), with a fixed tooltip, "Hardware Info". Explorer sends
   clicks on it back to this program's own window as ordinary window messages.
2. Keeps the same icon after restoring the window. Switching to Taskbar,
   resetting settings or exiting removes it.
3. Shows a small standard Windows menu (Show Hardware Info, Exit) on a right click.
4. Lets Explorer's "taskbar was re-created" broadcast reach an elevated window
   (one `ChangeWindowMessageFilterEx` call, for that one message), so the icon
   can be added back if Explorer restarts.

If Windows hides the icon, launching the window again can restore it. After
any elevation decision and before sampling, `src/ui/window.rs` looks only for
windows with Hardware Info's exact class and title on the current desktop.
Only a hidden, minimized match receives a local restore request, with the new
instance's elevation flag and no sensor or device data. The receiver restores
only a tray window with matching privileges. `tests/privacy.rs` pins the
window lookup and message payload. No process is opened, no new message
filter is installed and no Explorer preferences are read or changed.

It never shows balloon or toast notifications, which would hand text from the
program to the shell; never registers a persistent identity for the icon; and
launches, opens, loads and sends nothing. `shell32.dll` and `user32.dll` were
already imported (for the elevation relaunch and the window), so the import
allowlist did not change; the checks below confine the Shell API to the handful
of names the tray needs, in that one file. This use was added at the owner's
request for a minimize-to-tray feature.

## What it writes

Only the window's settings, and only when you change one in the
**Settings** menu: five DWORD values under
`HKEY_CURRENT_USER\Software\Hardware Info`.

| Value                | Meaning                                                         |
| -------------------- | --------------------------------------------------------------- |
| `RefreshSeconds`     | How often sensors are read: 1, 2 or 5                           |
| `TemperatureUnit`    | 0 for Celsius, 1 for Fahrenheit                                 |
| `Theme`              | 0 to match Windows, 1 for light, 2 for dark                     |
| `RunAsAdministrator` | 1 to ask for administrator rights at start (default), 0 for not |
| `MinimizeToTray`     | 0 to minimize to the taskbar (default), 1 for the system tray   |

They hold preferences only, never readings or anything about the machine, and
only the current user's own registry hive is touched. **Settings > Reset to
defaults** deletes the key, and deleting `Software\Hardware Info` yourself does
the same. An unreadable or unknown value falls back to its default. If the
registry cannot be written, the settings simply last for that session. The
terminal tool ignores them and reads and writes nothing.

## How it is enforced

`tests/privacy.rs` runs with every `cargo test` and in CI. It fails when:

1. `Cargo.lock` contains any crate other than `hardware-info`, `windows-sys` and
   `windows-link`.
2. `Cargo.toml` enables a `windows-sys` feature for networking or cryptography.
3. Source code under `src/` uses a network, process-launching or dynamic-loading
   API. One exception is the `ShellExecuteW` call in
   `src/ui/elevation.rs`, which a separate test pins: exactly one call, the
   `runas` verb, the program's own path from `GetModuleFileNameW` and no
   arguments. Another pinned call in `src/ui/github_links.rs` may open only the
   fixed author website with `open`, no arguments and explicit command activation.
   The only other use of the Shell API allowed is the fixed list of
   names `src/ui/tray.rs` imports (add, set the version of and delete one
   notification-area icon); a third test pins that list, the four
   `Shell_NotifyIconW` calls, the tooltip and the absence of balloon
   notifications, and a fourth confines `ChangeWindowMessageFilterEx` to one
   call for the taskbar-created message. Any other use of the Shell API,
   anywhere, fails.
4. Either built executable imports any DLL outside a short allowlist of core
   Windows libraries (which includes `shell32.dll`, for the elevation
   relaunch, tray icon and explicit author-website handoff). A
   network library such as `ws2_32.dll`, `winhttp.dll` or `wininet.dll` is
   therefore rejected even if the source scan missed it.
5. Any source file other than `src/ui/settings_store.rs` uses a registry-write or
   file-write API, or `settings_store.rs` changes its key, touches another
   registry hive or uses the file system.
6. Any source file names identifying data in code: serial numbers, asset tags,
   UUIDs, machine GUIDs, product IDs, computer or user names, MAC or physical
   addresses, or network adapter listings (case-insensitive; comments may name
   them to explain what is excluded).
7. Any file other than `src/lib/smbios.rs` reads the firmware table.
8. The SMBIOS parser reads any field other than a pinned list of offsets (the
   fields named in [Identifying data is never read](#identifying-data-is-never-read)).
   A new read, for example of the serial number, fails until the owner approves it.
9. The read-only fan device open, the allowed Surface command frames or their
   `DeviceIoControl` call site change.

These guards were exercised with a deliberate violation (a UDP socket): both the
source scan and the import check failed, as intended. The write guard (item 5)
was exercised the same way with a registry-write call in another file, and failed
as intended. The elevation guards were exercised by adding a parameter to the
`ShellExecuteW` call and by adding a `ShellExecuteExW` use in another file; both
failed as intended. The identity-data guard (item 6) and the SMBIOS offset pin
(item 8) were exercised by adding a serial-number token to a source file and an
extra field read to the parser; both failed as intended. The tray guards were
exercised by importing a balloon-notification flag in `tray.rs`, importing a
Shell name in `window.rs` and adding a second message-filter call; all three
failed as intended.
The author-website guard was exercised by adding an unapproved query to the
fixed destination; it failed as intended, without launching a browser.

Adding an entry to any allowlist is a privacy decision that requires the owner's
explicit approval, a note on this page and a changelog entry.

## Verify it yourself

With the window running:

```powershell
$p = Get-Process hardware-info
Get-NetTCPConnection -OwningProcess $p.Id -ErrorAction SilentlyContinue   # expect nothing
Get-NetUDPEndpoint   -OwningProcess $p.Id -ErrorAction SilentlyContinue   # expect nothing
```

List an executable's imported libraries (Visual Studio Build Tools provide
`dumpbin`):

```powershell
dumpbin /imports target\release\hardware-info.exe
```

Expect only `kernel32`, `user32`, `gdi32`, `advapi32`, `pdh`, `setupapi`, `dwmapi`,
`ntdll`, `shell32` (elevation, tray and the author-website handoff) and `api-ms-win-core-*`.

See exactly what the program has saved (nothing until you change a setting, and
nothing at all after **Settings > Reset to defaults**):

```powershell
reg query "HKCU\Software\Hardware Info"
```

For defense in depth you can also block the program with Windows Firewall
(requires an elevated prompt):

```powershell
New-NetFirewallRule -DisplayName "Block Hardware Info" -Direction Outbound `
  -Program "C:\path\to\hardware-info.exe" -Action Block
```

The app behaves identically with the rule in place. Opening the author website
hands it to a separate browser process, which this firewall rule does not block.

## What these checks do not prove

They describe this program's own code and dependencies. They cannot vouch for
Windows components it calls, such as `pdh.dll` and `setupapi.dll`, and they are
not a substitute for reading the source, which is small. The firmware-table
guards pin which fields the parser reads; they cannot show what the firmware
stored in those fields, and a maker could put anything in a descriptive string.
A release build you did
not compile yourself should be verified with the commands above.
