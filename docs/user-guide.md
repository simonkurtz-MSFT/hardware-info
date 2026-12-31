# User guide

## Window

Each version allows one dashboard per Windows session, including across administrator and standard-user launches. Different versions can run side by side.
Starting a version already running does not open another window. If that version is hidden in the notification area and has the same privilege level, launching it restores the window.
If Windows cannot establish the single-window reservation, the app reports an error instead of opening a duplicate.

The window displays System, Network, Bluetooth, active Displays, optional Mainboard and BIOS, Power & Battery,
Fans, Storage, Temperatures, CPU, GPU, NPU and Memory cards, and a This app card. Displays show their reported
desktop resolution, refresh rate, orientation and connection type.

Unavailable values and not-detected components are hidden by default, including cards with no visible values. **Settings > Show unavailable values** restores grayed-out placeholders and
their explanations immediately, without waiting for another sample. This display preference is saved locally and survives privilege restarts. Reset to defaults turns it off.
Available zero readings remain visible; absence never means zero or proof that a component is missing or healthy. Explicit operation warnings remain visible.

The Displays card is read-only and updates when Windows reports a display configuration change. Each monitor is grouped under its own heading with available manufacturer and model details, followed
by resolution, refresh rate, orientation and connection. With unavailable values enabled, unsupported values are shown as unavailable; if Windows denies or cannot perform the query, the card shows the
Windows error code. Serial numbers and other identifying monitor fields are not read or saved. A small vertical gap separates each display's details.

Power & Battery shows the Windows-reported AC or battery power source and each detected battery's available readings.
Capacity retention and time are estimates, not diagnoses or guarantees.
Surface Smart Charging can cap current charge; its effect on reported full-charge capacity is not established.
Charger wattage is unavailable when Windows does not report it separately from the battery rate. See [Sensors and limitations](sensors.md#batteries-and-power).
Battery readings are labeled, including their charging state, battery rate and estimated time to full or remaining time.
While a battery remains listed, a previously displayed battery field stays visible as unavailable if its reading is lost. This visibility history is kept only in the current window process;
other dashboard values and removed batteries do not yet have this protection.

Storage lists each Windows-enumerated disk by an ordinal label, including attached external drives
that Windows exposes as disk interfaces. It shows the available model description, capacity,
connection type and internal/external classification, plus supported temperature and NVMe health
readings. Classification is unknown when the reported connection does not establish a reliable
type; missing properties are unavailable, not zero or proof of health. Storage refreshes every five
minutes while the window is active; a query may wake an idle drive. See
[Storage temperatures and NVMe health](sensors.md#storage-temperatures-and-nvme-health).

The window opens while its first sensor sample is collected in the background. With unavailable values enabled, Fans and Temperatures show a collecting message until the sample arrives.
Otherwise those cards appear only when readings arrive. Additional readings can require scrolling after the initial window sizing.
The scrollbar stays between the full-width menu bar and footer. Its gutter remains reserved when
everything fits, so cards do not shift sideways when new readings require scrolling.

The GPU and NPU cards number each SetupAPI device and group its properties under its heading.
Supported live DXCore metrics appear in separately numbered groups when Windows and the driver expose them.
These independent enumeration orders do not match devices across the two sources; identical numbers do not imply a match.
Firmware zones are not attributed to individual devices. Unsupported properties are hidden unless unavailable values are enabled.
The terminal tool does not collect DXCore metrics.

The Network and Bluetooth cards and terminal report list present Ethernet, Wi-Fi and Bluetooth radio hardware
by adapter name, manufacturer and bus type when Windows provides them. This is hardware inventory only;
using dock Ethernet does not hide a present Wi-Fi adapter, even when it is idle. Connection status, network
names and addresses, and paired or nearby Bluetooth devices are not collected.
Each adapter, optical drive, memory module and battery is individually numbered and grouped; memory slots
are shown separately even when their reported properties are identical. These ordinals are local to the
current inventory and are not persistent identifiers.

The Optical Drives card and terminal report list present CD-ROM setup-class devices by Windows device name,
manufacturer and bus type when those properties are available. CD, DVD or Blu-ray labels are inferred only
from Windows-provided model or description text and are never guessed from disc contents or media. The list
is reported even when no disc is inserted and does not open or read a disc. Disconnected or inaccessible
devices may be omitted or reported with unavailable properties.

It refreshes every second by default, follows the Windows light/dark setting and scales with display DPI. The Settings menu changes the refresh interval, temperature unit, theme, elevation mode,
minimize behavior and low/high tracking. **Settings > Track low/high readings** adds low and high
temperature markers and numeric fan-speed ranges for valid readings observed while enabled. Low and
high temperature markers use accent and hot colors, respectively. Tracking is off by default, held
only in memory for the current process, and cleared when disabled or when the app closes; neither
the preference nor readings are saved. **Settings > Label alignment** chooses left-aligned or right-aligned labels for
label/value rows. Left alignment is the default; right alignment adds vertically aligned colons and
keeps values in the same column. Sensor-bar layouts and unlabeled continuation rows are unchanged.

Sensor polling pauses while the window is minimized or you hold a border, corner or title bar in
Windows' interactive move/resize loop. During move/resize, displayed readings stay fixed while
layout and painting continue. A native query already in progress may finish, but its result will
not change readings during the drag. Release the mouse or cancel with Escape to resume polling
without replaying missed refreshes; the configured refresh interval is unchanged.

A fixed, single-line footer stays visible while dashboard cards scroll. It shows the installed
version, current privilege context and Hardware Info's own CPU and private working-set memory use. Compact
labels use `n/a` when Windows cannot provide a reading.
Process CPU is a share of the machine's total CPU capacity; it is not system-wide CPU use. It shows
`measuring` until a CPU baseline exists and `unavailable` if Windows cannot read the process times.
Private RAM excludes shared pages and corresponds to Task Manager's Memory column. It is unavailable
if Windows cannot read it. Only a newer release appears as a green,
keyboard-accessible link in the footer; other release-check states are shown in About. The footer only
displays the result of an existing manual or opted-in startup check; it never starts a check itself.
Activating the link opens the release page in the browser.

Click a section header to collapse or expand it; each section keeps its own state across restarts.
Drag a section by its grip (the pointer becomes a hand) to change its order or move it between
columns. For a keyboard alternative, press F6 to begin rearranging, use Tab or Shift+Tab to select a
section, Up/Down to reorder it, Left/Right to move it between columns, then Enter or Space to save;
Escape cancels. The section layout is saved in the current user's settings. Reset to defaults restores
settings, including left alignment, expanded sections and the original section layout, and clears saved
window placement.

Each section has a copy icon button immediately left of its drag handle. Tab or Shift+Tab reaches it,
and Enter or Space copies the section's visible values as plain text; hovering or focusing the icon
explains the action. Values hidden by **Show unavailable values** are omitted, and placeholders are
copied only when shown. Collapsed sections copy only their heading. A successful copy is briefly
confirmed in the footer; failures show a Windows error. The app writes to the local Windows clipboard
only and does not read, save or transmit the copied text. Windows clipboard history or synchronization
follows its own settings.

Hover over Settings to open its menu without clicking. The menu remains open after a selection so you can change more than one option. A privilege change may restart the window.

Numbers use the interactive user's Windows regional grouping and decimal separators, including custom settings. Restart the window after changing these settings. If Windows cannot provide valid
number preferences, the window reports the error and displays ungrouped numbers with a decimal point.

Hover or keyboard-focus the blue information buttons for an explanation of a reading or limitation. Press Escape or move away to dismiss a popup. Tab and Shift+Tab move between controls. F10 or Alt+S
opens the Settings menu.

**Settings > Release checks** offers Off, Release and Pre-release. Off is the default and disables
startup and manual checks. Release selects stable releases; Pre-release selects the newest stable or
prerelease version by SemVer precedence. Selecting either enables checks on the next startup and
makes the manual About check available. The startup check begins when the window is
shown, including after a startup privilege handoff. About stays open while checking. When a
newer matching release is found, its green version link appears below the installed version in
About and in the footer. Release status and the GitHub request-metadata notice appear in About's
Releases section. When shown, Last checked is the local date and time (including seconds) when the
check started; it is kept only for the current session. Select either version link to open that release on GitHub; the browser makes its
own request. About's Privacy Policy command opens the packaged `privacy.txt` beside the executable.
In a development build without that package copy, it opens the checked-in `docs/privacy.md`;
it never falls back to a GitHub policy URL. Existing explicit opt-ins are carried forward as the
corresponding channel.
About's MIT License command opens the plain-text `license.txt` beside the executable; development
builds use the repository's `LICENSE` file.

The window asks Windows for Administrator access by default. Settings > Run as can switch immediately between Administrator and Standard user. If elevation is declined or the replacement fails, the
current window remains open. A fan sensor that is available only through Surface Serial Hub may require elevation.

## Terminal

Run a one-shot local report:

```powershell
cargo run --release --locked --bin hardware-info-cli
```

Add `--json` for a single-line JSON document or `--help` for usage. The release executables are self-contained and can be copied outside the repository.
Terminal text follows the current user's Windows regional number settings; JSON numbers remain locale-independent. If settings cannot be read, text mode warns on standard error and uses ungrouped
numbers with a decimal point.

The CLI prints the same supported sensor and system data as the window except for the process meter. The window's unavailable-value preference does not change terminal or JSON output.
It does not request elevation automatically; run an elevated terminal if an existing sensor source requires it.

## Reading limitations

Firmware names and Windows APIs determine which data is available. An absent ACPI fan or a thermal-zone name does not prove that a component is missing or healthy. The app leaves unavailable values
out or reports them as unavailable rather than fabricating readings.

See [Sensors and limitations](sensors.md) for source-specific behavior, [Privacy](privacy.md) for persistence and network boundaries, and [Development layout and tests](development.md) for building
and validation.
