# Sensors and limitations

What Hardware Info reads, what it deliberately does not, and why some values show as "n/a".

## Temperatures

**Source:** the Windows `Thermal Zone Information` performance counters, queried with the PDH API on the local machine. The app asks for `\Thermal Zone Information(*)\High Precision Temperature`
(tenths of a kelvin) and falls back to `\Temperature` (whole kelvin) on versions without it. Neither needs administrator rights or a driver.

**What a "zone" is:** an ACPI thermal zone defined by your firmware, with a name such as `\_SB.TZ01`. Windows does not say which component a zone measures, so the window shows the short name (`TZ01`)
and `--json` includes the full path. Zones often correspond to places like the CPU package, skin, battery or charger, but the mapping is vendor-specific.

**"Hottest"** is the highest valid zone, shown as one line in the terminal text and in `--json`. It is a useful overall indicator, but it is **not guaranteed to be the CPU die temperature**. The
window does not show it.

### Grouping by System, CPU, GPU and NPU

The window and both terminal formats list zones in groups, and `--json` gives each zone a `group` of `system`, `cpu`, `gpu` or `npu`. A group with no zones is left out rather than shown empty.

Windows does not say which component a thermal zone measures. The GPU driver interface in `gdi32.dll` returned no usable temperature on the hardware tried. Other Windows or vendor interfaces may
expose additional readings, but they are not used here. The app assigns a zone to CPU, GPU or NPU **only when the firmware's own name for it says so**:

| Group  | A zone is placed here when its name, or the name of a parent scope, contains                      |
| ------ | ------------------------------------------------------------------------------------------------- |
| NPU    | `npu` or `vpu`                                                                                    |
| GPU    | `gpu`, `gfx` or `vga`                                                                             |
| CPU    | `cpu`                                                                                             |
| System | anything else: board, skin, battery, charger and every zone with an anonymous name such as `TZ01` |

Each path segment is checked from the zone's own name outward, so `\_SB.PCI0.GFX0.TZ01` is a GPU zone because it sits under `GFX0`. The app never guesses from a sensor's position or value, and a group
with no identified sensor is left out instead of borrowing a reading. When CPU, GPU or NPU is left out, a short note explains that Windows does not say what a zone measures.

**Expect System to hold most zones.** Firmware often gives zones anonymous names such as `TZ01`, and those all land in System, so the CPU, GPU and NPU groups are left out. The name-based assignment is
unit-tested, but it has not been observed on hardware whose firmware names its zones. Treat a CPU, GPU or NPU zone as the firmware's label, not a guarantee, and the System group as "not attributed",
not "not the CPU".

**"n/a"** appears when a reading is not a plausible temperature: zero, or outside -20 to 150 °C. Firmware commonly reports 0 K or a fixed placeholder (for example -40 °C) for sensors that are absent
or inactive. The app shows these as unavailable rather than printing a misleading number.

## Fan speed

**Source:** each standard ACPI fan device (hardware ID `PNP0C0B`, interface class `GUID_DEVICE_FAN`). The app opens it read-only and evaluates the ACPI `_FST` (fan status) method through
`IOCTL_ACPI_EVAL_METHOD`, which returns `{Revision, Control, Speed}`. Speed `0xFFFFFFFF` means "unknown" and is shown as "n/a".

A fan device may be present even when the request fails, returns no bytes or contains no usable RPM. The app never converts a control setting to a speed.

### Surface Serial Hub

If **none** of the ACPI fans has a speed, the app looks for one installed Microsoft Surface Serial Hub (`ACPI\MSHW0084`). A standard user sees a note that running as Administrator **may** reveal fan
speed. Without confirmed elevation, the app never opens the hub. No hub means no elevation suggestion.

An elevated process tries a read-only handle. It asks the Surface System Aggregator Module (SAM) for the fan count, then reads the tachometer for each reported fan (one or two supported). A zero count
triggers no RPM requests. The `Fan 1` and `Fan 2` rows replace unreadable ACPI rows; there is no reliable mapping between the two numbering schemes. A failed or unsupported query leaves the speed
unavailable. Hover over the blue **i** beside **Fans** in the window for the reason, elevation hint or firmware caveat. The terminal prints these notes inline and includes them in JSON `warnings`. A
transport failure or timeout disables further hub requests until restart.

**These are firmware-reported RPM, not guaranteed instantaneous speed.** The firmware can smooth or cache a reading; zero is not proof of a stopped fan. The app never substitutes a requested speed,
cooling profile or PWM percentage. Malformed replies and RPM above 30,000 are unavailable, not zero.

This is an undocumented Windows interface. The driver may reject read-only access, and support varies by model and firmware. The protocol references are
[Surface Toolbox](https://github.com/mkroshana/surface-toolbox/blob/8d2c61e04809223d2f92c78e03b8e44196e674cc/README.md#L61-L85),
[Surface Fan's measurement findings](https://github.com/HanChangHun/surface-fan-control/blob/fa2c80b42a9aa72f3bf79e056fc7f4cfc4401494/docs/low-speed-findings.md) and the
[Linux Surface fan driver](https://docs.kernel.org/hwmon/surface_fan.html). None is a runtime dependency. See [Privacy](privacy-technical.md#administrator-elevation) for the access restrictions.

## Batteries and power

**Source:** battery-class ports enumerated by SetupAPI, opened read-only, and queried through `IOCTL_BATTERY_QUERY_TAG`,
`IOCTL_BATTERY_QUERY_INFORMATION` and `IOCTL_BATTERY_QUERY_STATUS`. The app requests an immediate result and does not require elevation.

Each port with a valid current battery tag is listed separately. A port is not assumed to contain a battery. Tags are re-read on every sample, so
removal or replacement is retried on the next sample. Denied, incomplete or stale results are shown as unavailable, not as proof that no battery
exists. Device paths and tags are transient; battery serial numbers and unique IDs are never queried or retained.

The system power source is read separately through `GetSystemPowerStatus`. This reports whether Windows is on AC or battery power, but not watts.
Absolute capacity is reported in mWh; reported mW rates are converted to W for display. The app does not claim mAh or mA, instantaneous current,
charger wattage or whole-computer power draw. With `BATTERY_CAPACITY_RELATIVE`, physical units and rates are unavailable, although comparable relative
values can still support a charge percentage or capacity-retention estimate. Retention compares full-charge capacity with design capacity; it is not
a health diagnosis. Surface Smart Charging can limit the current charge to 80%, but it is not established whether that limit changes the reported
full-charge capacity. The estimate cannot establish whether Smart Charging caused a lower value. A cycle count of zero means the driver does not
support a counter and is shown as unavailable.

Charge state is `Charging`, `Charged`, `Discharging`, or `Unknown` when the reported flags and values support that label. Time until full or remaining
is a rough estimate based on current capacity and reported rate, not a Windows countdown; changing power use can make it inaccurate. Missing, zero,
contradictory or extreme inputs leave the estimate unavailable. The charger wattage remains unavailable because this source does not supply it.

The CLI JSON includes `batteryAvailability` (`available`, `partial`, `noBattery`, or `unavailable`) and `batteries`. An empty list alone does not
establish that no battery exists.

Local Windows x64 validation detected a battery and an available remaining-capacity field without recording readings. Charging, discharging,
multiple-battery, denied-access and hot-swap behavior are covered by synthetic tests or remain hardware-dependent; native ARM64 hardware was not
available for validation.

## Optical drives

**Source:** present devices in the Windows `CDROM` setup class, enumerated locally through `setupapi.dll`.
The inventory requires no elevation and does not open a drive, insert or eject media, or read disc contents.
Disconnected devices are not present and are omitted; enumeration or property failures remain unavailable
or partial rather than being treated as proof that no optical drive exists.

The window and terminal report each present drive separately with the Windows device name, optional
description, manufacturer and bus type. `CD`, `DVD` or `Blu-ray` is an inferred local label used only when
Windows-provided text identifies the type. Unknown types remain "Optical drive" instead of fabricating a
capability. No disc is required for the drive to remain in the inventory.

## Storage temperatures and NVMe health

The window enumerates present disk interfaces with SetupAPI and opens each path read-only on its background sampling thread. Paths are used only for
local access, discarded after the query, and replaced in the display by `Drive 1`, `Drive 2`, and so on. The model comes from Windows' descriptive
device property and may be generic or unavailable. Capacity comes from `IOCTL_DISK_GET_LENGTH_INFO`.

Connection type comes from the fixed header of a read-only `StorageDeviceProperty` query. The reader requests only the 36-byte descriptor header to
read Windows' bus type; it does not parse trailing strings or persistent identifiers. USB and IEEE 1394 are classified as external, while ATAPI, ATA,
SATA and NVMe are classified as internal. Other or unsupported bus types are shown as unknown rather than guessed. This describes the connection
Windows reports and may not identify an enclosure's underlying drive technology.

Windows storage property queries request `StorageDeviceTemperatureProperty` for drive sensors and `StorageAdapterTemperatureProperty` for controller
sensors. Values are in Celsius and follow the selected temperature unit in the window. Multiple temperature sensors are supported; the first plausible
reading is shown for each category. Unavailable properties remain `n/a`.

For devices and drivers that support NVMe protocol-specific property queries, the window requests only the standard SMART/health log page. It displays
the critical-warning flags, NVMe composite temperature, available spare and its threshold, percentage used, media errors and power-on hours. Missing
fields remain unavailable. A missing query is not zero or proof of a healthy drive; critical-warning flags are reported data, not a diagnosis.
Percentage used is an estimate and can exceed 100%; it is not a universal health score or a prediction of failure.

SATA, RAID, USB bridges and vendor drivers may not expose temperature or NVMe health properties. Access can be denied, and a device can disappear
during enumeration; the window reports partial or unavailable results rather than treating a failed query as a healthy device. It never elevates
automatically. Queries run in the background and refresh every five minutes while the window is active; a controller or drive may wake to answer.
The terminal and its JSON output do not collect or include storage data.

Storage parsers and dashboard formatting use synthetic fixtures. Hardware, transport and driver support have not yet been verified on Windows 11 x64 or
ARM64 in this change.

## Device, CPU, GPU and NPU names

These are read once at startup and are informational; none needs administrator rights or a driver.

| Item                  | Source                                                                                                      | Notes                                                                                                                                      |
| --------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Device make and model | Registry `HKLM\HARDWARE\DESCRIPTION\System\BIOS`: `SystemManufacturer`, `SystemProductName`, `SystemFamily` | These are the SMBIOS strings the firmware supplies.                                                                                        |
| CPU                   | Registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0`: `ProcessorNameString`                       |                                                                                                                                            |
| GPU                   | Present devices of the Windows `Display` setup class, via `setupapi.dll`                                    | One line per adapter. The virtual "Remote Display Adapter" that Windows adds to remote desktop sessions is hidden because it is not a GPU. |
| NPU                   | Present devices of the Windows `ComputeAccelerator` setup class, via `setupapi.dll`                         | Windows lists neural processing units here once their driver is installed.                                                                 |

**Make and model are only as good as the firmware.** Some manufacturers, and many pre-release or white-box machines, leave template text such as `To be filled by O.E.M.` or `System Product Name` in
these fields. When the manufacturer or model looks like that, the app still shows what the firmware said and adds a note that it is a placeholder; it never substitutes a guess. If a field is empty the
device shows "not reported by firmware". Some makers (for example Lenovo) store the marketing name in `SystemFamily` rather than the model, so the family is appended in parentheses when it adds
information.

**"not detected"** means Windows does not list that kind of device. For an NPU this can mean the machine has none, or that its driver is not installed, or that the vendor registers it under a
different device class. No name is inferred from the CPU model.

GPU and NPU names are shown as Windows lists them. Other vendors' NPUs and multi-GPU machines have not been observed.

### Graphics and neural-processing details

**GPU source:** present devices in the Windows `Display` setup class. The window and terminal add the device description, manufacturer, driver provider and driver version that Windows stores for each
adapter, when available. Names and details are read within the same present-device enumeration. SetupAPI supplies the friendly name, description and manufacturer; only `ProviderName` and
`DriverVersion` are read from the device's driver key. No device instance ID or other machine-part identifier is read.

**NPU source:** present devices in the Windows `ComputeAccelerator` setup class. Windows calls this a compute accelerator, not every member is known to be a neural processing unit. The app shows the
name, manufacturer and driver version and provider only when Windows reports them. It does not infer TOPS or capabilities from a marketing name or CPU model.

The window uses DXCore (`dxcore.dll`) to enumerate adapters classified by Windows as GPU or NPU and to query supported aggregate adapter properties and states. It may show the driver description,
integrated status, dedicated/shared memory capacity, physical-node and per-node engine counts, and live per-node temperature, dedicated/shared committed and resident memory, memory frequency, engine
activity and engine frequency. Each property/state is checked for support before use; failed or unsupported readings remain unavailable, as do temperatures outside -40 to 200 °C and zero frequencies.
Engine activity is calculated from the change in DXCore's cumulative engine-running-time counter over the sample interval. It is bounded to 0–100%, and is unavailable for the first sample or after a
counter reset. DXCore enumeration is independent of SetupAPI's names.
The app does not read adapter identifiers or match a DXCore index to a SetupAPI device; the displayed index is only its enumeration order.

DXCore is used only by the window. The terminal's `gpus` and `npus` JSON arrays remain name lists, and its `gpuDetails` and `npuDetails` fields are unchanged; it does not collect these live metrics.
The app never queries process-specific DXCore state, GPU power, or per-adapter fan speed. The separately sampled firmware-name-grouped zones are shown under the relevant window card too, but **are not
guaranteed GPU/NPU temperatures or mapped to an individual device**. Generic zones and system fans are never substituted. When no adapter or accelerator is listed, the app says `not detected`;
unavailable properties are shown as unavailable. Multi-GPU systems, NPU vendors, named zones and all metric states have not been verified on all hardware or on ARM64. A driver update or adapter change
may require restarting the window to refresh the enumerated adapter list.

The CLI's `gpus` and `npus` JSON arrays remain name lists. The `gpuDetails` and `npuDetails` arrays have one object per enumerated device, with `name`, `description`, `manufacturer`, `driverProvider`
and `driverVersion`; missing optional values are `null`. Firmware zones remain in the separate `temperatures` array and are not linked to an individual device.

### Wired, wireless and Bluetooth hardware

The Network and Bluetooth cards and terminal report inventory the present Windows `Net` setup class and Bluetooth setup class
through `setupapi.dll`. Network devices are included only when Windows reports a physical bus enumerator;
software and virtual adapters are omitted. Ethernet and Wi-Fi labels are used only when the device description
explicitly identifies the type. Other physical network adapters remain visible as an unclassified network
adapter rather than being guessed.
The inventory includes each eligible device that Windows currently reports as present, regardless of which
adapter is carrying traffic; using dock Ethernet does not hide an idle Wi-Fi adapter.

The Bluetooth list includes devices whose driver service identifies a Bluetooth radio (`BTHUSB` or `BTHMINI`).
Other Bluetooth-class devices, including paired peripherals, are not listed. For each included device, the app
shows the Windows device name, manufacturer and bus type when available; missing properties remain unavailable.
The inventory is local and read-only and does not require an active connection. The app does not collect
connection state, network names, IP or physical addresses, network history, or nearby or paired Bluetooth
devices. It does not scan for networks or devices, connect to them, or send this information elsewhere.

## Processor, memory and mainboard details

The **Processor**, **Memory** and **Mainboard and BIOS** cards in the window, and the matching sections in the terminal text and `--json` (`processor`, `memory`, `mainboard`), show the kind of
specification a system-information tool shows. None of it needs administrator rights or a driver. It is read once at startup, except the two rows marked live. A row whose value Windows or the firmware
does not supply is left out, and so is a card with no rows. On the mainboard card a blank value or an unfilled factory template such as `Default string` counts as not supplied.

| Row                                                         | Source                                                                                                                                      | Notes                                                                                                                                                                                     |
| ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Vendor, Identifier                                          | Registry `...\CentralProcessor\0`: `VendorIdentifier`, `Identifier`                                                                         | Family, model and stepping as Windows words them.                                                                                                                                         |
| Cores, threads, core classes                                | `GetLogicalProcessorInformationEx`                                                                                                          | Threads are logical processors. Windows gives each core only a relative efficiency class, see below.                                                                                      |
| Base clock                                                  | Registry `...\CentralProcessor\0`: `~MHz`                                                                                                   | The nominal speed Windows reports for the first processor. On hybrid processors it can differ from the maker's rated base clock.                                                          |
| Current clock (live)                                        | Performance counters `\Processor Information(_Total)\Processor Frequency` times `% Processor Performance` divided by 100                    | An average over all processors, so it follows boost and power saving and can be above the base clock. Left out if Windows does not provide the counters.                                  |
| Maximum clock, External clock                               | SMBIOS processor record                                                                                                                     | Reported by the firmware, not measured.                                                                                                                                                   |
| L1 data, L1 instruction, L2, L3                             | `GetLogicalProcessorInformationEx`                                                                                                          | Shown as count × size. Mixed sizes (such as performance and efficiency cores) are listed together, for example `2 × 48 KB + 10 × 32 KB`. A cache shared by several cores is counted once. |
| Instruction sets                                            | Run-time CPU feature detection in the Rust standard library                                                                                 | A fixed, short list. x64: SSE4.2, AVX, AVX2, FMA, AES, SHA, AVX-VNNI, AVX-512. ARM64: NEON, AES, SHA2, SHA3, CRC32, LSE, DotProd, FP16.                                                   |
| Installed, Type, Speed, Modules                             | SMBIOS memory-device records                                                                                                                | Identical modules are merged (`8 × 4 GB, ...`), empty slots are counted, and individual rows appear only when modules differ.                                                             |
| In use (live)                                               | `GlobalMemoryStatusEx`                                                                                                                      | Of the memory available to Windows, which is a little less than what is installed. Rounded to 100 MB so that small changes do not force a redraw.                                         |
| Maker, Model, Version, BIOS vendor, BIOS version, BIOS date | Registry `...\System\BIOS`: `BaseBoardManufacturer`, `BaseBoardProduct`, `BaseBoardVersion`, `BIOSVendor`, `BIOSVersion`, `BIOSReleaseDate` | Whatever the firmware stored.                                                                                                                                                             |

**Core classes are inferred.** Windows reports only a relative efficiency class per core, higher meaning more performance-oriented. With two classes the app labels them "performance" and "efficiency",
with three it adds "low-power", and with more it falls back to "class N". That is an interpretation of the numbers, not something Windows states; only the two-class case has been seen on hardware.

**Speeds are in MT/s.** Memory is shown as transfers per second, the data rate the firmware reports, not the clock. For double-data-rate memory the clock is half that. "Rated" is the highest speed the
module supports and the unlabeled value is what it is configured to run at; they are shown together only when they differ.

**Identifying data is never read.** The firmware table that holds the memory and processor fields also holds serial numbers, asset tags and a unique ID. The reader takes a fixed list of descriptive
fields by offset and ignores the rest, and tests fail if that list grows; see [Privacy](privacy-technical.md#identifying-data-is-never-read).

**What this does not show**, compared with tools such as CPU-Z: core voltage and per-core clocks, the memory timings (CAS latency and so on), the SPD contents, graphics memory and benchmarks. Voltage
and timings need a kernel driver or vendor library; per-core clocks and the others are simply not implemented. None of that is faked or estimated.

## Administrator elevation

The window can run as Administrator: **Settings > Run as** (Administrator by default) asks Windows, through the UAC prompt, to restart the window elevated. Switching to Standard user also restarts
immediately when needed. The current window remains available until its replacement is verified and ready; if restart fails or UAC is cancelled, the current window stays open. The "This app" card
shows which rights it has. How that works and what it may do is on the [Privacy](privacy-technical.md#administrator-elevation) page. The terminal tool never elevates itself.

An elevated window or terminal can try the [Surface Serial Hub](#surface-serial-hub) when ACPI provides no fan speed. To try it in the window, select **Settings > Run as > Administrator** and approve
UAC. For the CLI, start it from an elevated terminal. Elevation does not guarantee a reading.

## Deliberately not used

These could reveal more sensors but are excluded to protect privacy, security and simplicity:

- **Kernel drivers** for embedded-controller or SuperIO access (for example WinRing0 or PawnIO). They need administrator rights, must be signed, and have been a source of privilege-escalation
  vulnerabilities.
- **Third-party hardware libraries and DLLs** (for example the sensor libraries of monitoring tools or a manufacturer's management library). Loading one means running code that `tests/privacy.rs`
  cannot inspect, and the program does not load libraries at run time. Even with administrator rights available, adding one needs the owner's explicit approval of the specific library, how it would be
  linked, and a note in [Privacy](privacy.md).
- **Other vendor-specific WMI or private interfaces.** The Surface fan queries above are the only exception. Other interfaces differ per manufacturer and cannot be verified without that hardware.
- **Anything over the network.** See [Privacy](privacy.md).

## Adding a sensor source

1. Put units, parsing and labeling in a pure, unit-tested function (see `src/lib/temperature.rs` and `src/lib/fan.rs`).
2. Keep the Windows API calls in a small `platform` module with `SAFETY` comments.
3. Return the shared `model` types from `Sampler`.
4. Confirm it adds no network access, process launching, dynamic loading or driver. If it needs administrator rights, say so and show the value as unavailable without them. If it imports a new DLL,
   `tests/privacy.rs` will fail until the owner approves widening the allowlist and the change is documented in [Privacy](privacy.md).
5. Record the change in [CHANGELOG.md](../CHANGELOG.md).
