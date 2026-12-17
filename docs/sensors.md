# Sensors and limitations

What Hardware Info reads, what it deliberately does not, and why some values show
as "n/a".

## Temperatures

**Source:** the Windows `Thermal Zone Information` performance counters, queried
with the PDH API on the local machine. The app asks for
`\Thermal Zone Information(*)\High Precision Temperature` (tenths of a kelvin) and
falls back to `\Temperature` (whole kelvin) on versions without it. Neither needs
administrator rights or a driver.

**What a "zone" is:** an ACPI thermal zone defined by your firmware, with a name
such as `\_SB.TZ01`. Windows does not say which component a zone measures, so the
window shows the short name (`TZ01`) and `--json` includes the full path. Zones
often correspond to places like the CPU package, skin, battery or charger, but the
mapping is vendor-specific.

**"Hottest"** is the highest valid zone, shown as one line in the terminal text and
in `--json`. It is a useful overall indicator, but it is **not guaranteed to be
the CPU die temperature**. The window does not show it.

### Grouping by System, CPU, GPU and NPU

The window and both terminal formats list zones in groups, and `--json` gives
each zone a `group` of `system`, `cpu`, `gpu` or `npu`. A group with no zones is
left out rather than shown empty.

Windows does not say which component a zone measures, and no unprivileged Windows
interface reports a CPU, GPU or NPU temperature separately (the only temperature
counter set is `Thermal Zone Information`; the GPU driver interface in `gdi32.dll`
reported 0 for the Intel GPU on the development machine). So the app assigns a
zone to CPU, GPU or NPU **only when the firmware's own name for it says so**:

| Group  | A zone is placed here when its name, or the name of a parent scope, contains                      |
| ------ | ------------------------------------------------------------------------------------------------- |
| NPU    | `npu` or `vpu`                                                                                    |
| GPU    | `gpu`, `gfx` or `vga`                                                                             |
| CPU    | `cpu`                                                                                             |
| System | anything else: board, skin, battery, charger and every zone with an anonymous name such as `TZ01` |

Each path segment is checked from the zone's own name outward, so
`\_SB.PCI0.GFX0.TZ01` is a GPU zone because it sits under `GFX0`. The app never
guesses from a sensor's position or value, and a group with no identified sensor
is left out instead of borrowing a reading. When CPU, GPU or NPU is left out, a
short note explains that Windows does not say what a zone measures.

**Expect System to hold most zones.** On the development machine (a Surface laptop)
all thirteen zones have anonymous names, so only System is shown. The
name-based assignment is unit-tested, but it has not been observed on hardware
whose firmware names its zones. Treat a CPU, GPU or NPU zone as the firmware's
label, not a guarantee, and the System group as "not attributed", not "not the CPU".

**"n/a"** appears when a reading is not a plausible temperature: zero, or outside
-20 to 150 °C. Firmware commonly reports 0 K or a fixed placeholder (for example
-40 °C) for sensors that are absent or inactive. The app shows these as unavailable
rather than printing a misleading number.

## Fan speed

**Source:** each standard ACPI fan device (hardware ID `PNP0C0B`, interface class
`GUID_DEVICE_FAN`). The app opens it read-only and evaluates the ACPI `_FST` (fan
status) method through `IOCTL_ACPI_EVAL_METHOD`, which returns `{Revision,
Control, Speed}`. Speed `0xFFFFFFFF` means "unknown" and is shown as "n/a".

**Why you may see "n/a":** Windows has no general fan-speed API. A fan speed only
appears if your firmware implements `_FST` with a real RPM.

- On the development machine (a Surface laptop with an Intel Core Ultra 7 165U) an
  ACPI fan device is present and the call succeeds, but it returns no speed.
  Surface exposes its fan through its own management interface instead.
- Many laptops use the embedded controller or a vendor WMI interface for fans,
  which this app does not read.

The RPM parser is unit-tested against buffers built from the ACPI specification
layout, but it has not been observed returning a real RPM on hardware.

## Device, CPU, GPU and NPU names

These are read once at startup and are informational; none needs administrator
rights or a driver.

| Item                  | Source                                                                                                      | Notes                                                                                                                                      |
| --------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Device make and model | Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS`: `SystemManufacturer`, `SystemProductName`, `SystemFamily` | These are the SMBIOS strings the firmware supplies.                                                                                        |
| CPU                   | Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0`: `ProcessorNameString`                       |                                                                                                                                            |
| GPU                   | Present devices of the Windows `Display` setup class, via `setupapi.dll`                                    | One line per adapter. The virtual "Remote Display Adapter" that Windows adds to remote desktop sessions is hidden because it is not a GPU. |
| NPU                   | Present devices of the Windows `ComputeAccelerator` setup class, via `setupapi.dll`                         | Windows lists neural processing units here once their driver is installed.                                                                 |

**Make and model are only as good as the firmware.** Some manufacturers, and many
pre-release or white-box machines, leave template text such as
`To be filled by O.E.M.` or `System Product Name` in these fields. When the
manufacturer or model looks like that, the app still shows what the firmware said
and adds a note that it is a placeholder; it never substitutes a guess. If a field
is empty the device shows "not reported by firmware". Some makers (for example
Lenovo) store the marketing name in `SystemFamily` rather than the model, so the
family is appended in parentheses when it adds information.

**"not detected"** means Windows does not list that kind of device. For an NPU this
can mean the machine has none, or that its driver is not installed, or that the
vendor registers it under a different device class. No name is inferred from the
CPU model.

On the development machine (Intel Core Ultra 7 165U) the GPU is reported as
`Intel(R) Graphics` and the NPU as `Intel(R) AI Boost`, and the firmware's make and
model are template text (`874_GOA Product Name DV`). Other vendors' NPUs and
multi-GPU machines have not been observed.

## Deliberately not used

These could reveal more sensors but are excluded to protect privacy, security and
simplicity:

- **Kernel drivers** for embedded-controller or SuperIO access (for example
  WinRing0 or PawnIO). They need administrator rights, must be signed, and have
  been a source of privilege-escalation vulnerabilities.
- **Administrator elevation.** Tested and not used. The terminal tool was run once
  normally and once from an elevated prompt (High integrity level) on the
  development machine. The reports matched in everything compared: the same 13
  thermal zones with 11 valid readings, the same device, GPU and NPU names, and
  the fan still "n/a" because the firmware reports no speed. Elevation alone does
  not unlock embedded-controller or fan data; that needs a kernel driver, which is
  excluded above. Offering "run as administrator" would also mean relaunching the
  program with a different privilege level, which the privacy rules forbid
  (no launching other processes). So there is no such setting. Revisit it only if
  a specific sensor is shown to need it on real hardware, with the owner's
  approval.
- **Vendor-specific WMI or private interfaces.** They differ per manufacturer and
  cannot be tested without that hardware. They may be added as separate, optional
  providers later.
- **Anything over the network.** See [Privacy](privacy.md).

## Adding a sensor source

1. Put units, parsing and labeling in a pure, unit-tested function (see
   `temperature.rs` and `fan.rs`).
2. Keep the Windows API calls in a small `platform` module with `SAFETY` comments.
3. Return the shared `model` types from `Sampler`.
4. Confirm it needs no network, no process launching, no dynamic loading, no
   elevation and no driver. If it imports a new DLL, `tests/privacy.rs` will fail
   until the owner approves widening the allowlist and the change is documented in
   [Privacy](privacy.md).
5. Record the change in [CHANGELOG.md](../CHANGELOG.md).
