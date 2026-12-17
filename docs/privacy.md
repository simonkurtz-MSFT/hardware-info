# Privacy

Hardware Info is designed so that nothing it reads can leave your computer.
This page states the guarantees, how they are enforced, and how to check them
yourself without trusting this document.

## Guarantees

- **No network access.** No sockets, HTTP, DNS, update checks, telemetry, crash
  reporting, accounts or licensing. The program does not even link a networking
  library.
- **No other processes or code loading.** It never launches programs, opens URLs
  or loads libraries at run time.
- **No sensor data at rest.** Readings, device details and history are never
  written anywhere, and closing the window discards them. The one thing saved is
  your three display settings (see [What it writes](#what-it-writes)). No files
  are written.
- **No elevation, no drivers.** It runs as a normal user and installs nothing.
  Running it elevated was tested and unlocks no extra reading, see
  [Sensors and limitations](sensors.md#deliberately-not-used).

## What it reads

| Source                                                                                                 | Used for                                                                                         |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| Performance counters `\Thermal Zone Information(*)` (via `pdh.dll`, local machine only)                | Temperatures                                                                                     |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0` (read)                                  | CPU name                                                                                         |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS` (read)                                                | Device make and model                                                                            |
| Device enumeration of the `Display` and `ComputeAccelerator` classes (`setupapi.dll`, read-only names) | GPU and NPU names                                                                                |
| Registry `HKCU\...\Themes\Personalize\AppsUseLightTheme` (read)                                        | Light or dark window                                                                             |
| Registry `HKCU\Software\Hardware Info` (read, see [What it writes](#what-it-writes))                   | Your saved display settings                                                                      |
| Device enumeration of ACPI fan devices (`setupapi.dll`) and a read-only `_FST` status call             | Fan speed                                                                                        |
| `GetNativeSystemInfo`, `GetActiveProcessorCount`                                                       | Architecture and processor count                                                                 |
| `GetProcessTimes` and `K32GetProcessMemoryInfo` on the program's own process handle (`kernel32.dll`)   | The "This app" card: this program's CPU and memory use. No other process is opened or inspected. |

## What it writes

Only the window's display settings, and only when you change one in the
**Settings** menu: three DWORD values under
`HKEY_CURRENT_USER\Software\Hardware Info`.

| Value             | Meaning                                     |
| ----------------- | ------------------------------------------- |
| `RefreshSeconds`  | How often sensors are read: 1, 2 or 5       |
| `TemperatureUnit` | 0 for Celsius, 1 for Fahrenheit             |
| `Theme`           | 0 to match Windows, 1 for light, 2 for dark |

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
   API.
4. Either built executable imports any DLL outside a short allowlist of core
   Windows libraries. A network library such as `ws2_32.dll`, `winhttp.dll` or
   `wininet.dll` is therefore rejected even if the source scan missed it.
5. Any source file other than `src/ui/settings_store.rs` uses a registry-write or
   file-write API, or `settings_store.rs` changes its key, touches another
   registry hive or uses the file system.

These guards were exercised with a deliberate violation (a UDP socket): both the
source scan and the import check failed, as intended. The write guard (item 5)
was exercised the same way with a registry-write call in another file, and failed
as intended.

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
`ntdll` and `api-ms-win-core-*`.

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

The app behaves identically with the rule in place.

## What these checks do not prove

They describe this program's own code and dependencies. They cannot vouch for
Windows components it calls, such as `pdh.dll` and `setupapi.dll`, and they are
not a substitute for reading the source, which is small. A release build you did
not compile yourself should be verified with the commands above.
