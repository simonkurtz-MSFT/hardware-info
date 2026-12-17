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
- **No data at rest.** It writes no files and no registry values and keeps no
  history. Closing the window discards everything.
- **No elevation, no drivers.** It runs as a normal user and installs nothing.

## What it reads

| Source                                                                                                 | Used for                                                                                         |
| ------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| Performance counters `\Thermal Zone Information(*)` (via `pdh.dll`, local machine only)                | Temperatures                                                                                     |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0` (read)                                  | CPU name                                                                                         |
| Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS` (read)                                                | Device make and model                                                                            |
| Device enumeration of the `Display` and `ComputeAccelerator` classes (`setupapi.dll`, read-only names) | GPU and NPU names                                                                                |
| Registry `HKCU\...\Themes\Personalize\AppsUseLightTheme` (read)                                        | Light or dark window                                                                             |
| Device enumeration of ACPI fan devices (`setupapi.dll`) and a read-only `_FST` status call             | Fan speed                                                                                        |
| `GetNativeSystemInfo`, `GetActiveProcessorCount`                                                       | Architecture and processor count                                                                 |
| `GetProcessTimes` and `K32GetProcessMemoryInfo` on the program's own process handle (`kernel32.dll`)   | The "This app" card: this program's CPU and memory use. No other process is opened or inspected. |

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

These guards were exercised with a deliberate violation (a UDP socket): both the
source scan and the import check failed, as intended.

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
