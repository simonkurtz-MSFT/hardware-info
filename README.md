# Hardware Info

## What it is

A tiny, native Windows 11 app that shows your computer's **temperatures and fan
speeds**, the **device make and model and the CPU, GPU and NPU names and stable
adapter details**, and the
kind of detail a system-information tool shows: the processor's cores, caches,
clock speeds and instruction sets, the installed memory and the mainboard and
BIOS. It appears in a small window or as text/JSON in a terminal. It is built for
x64 and ARM64, is a few hundred kilobytes, and uses a few megabytes of memory.

**Hardware readings remain on the computer.** There is no telemetry or account
cloud. Release checks are opt-in and disabled by default. When enabled, the
window makes one anonymous HTTPS request at startup or when manually selected
in About. Everything else is read locally and shown on screen. Selecting the
author's website in About explicitly opens your browser;
the browser makes its own request, without any hardware readings or device
details from the app.

## Why use it

Monitoring tools often bundle drivers, services, ads or phone-home behavior. This
one reads local Windows interfaces, installs no drivers,
works without administrator rights (it asks for them by default, which you can
turn off), and its privacy rules are enforced by automated tests (see
[Privacy](docs/privacy.md)), so you can verify them yourself.

Use it when you want a quick, trustworthy look at how hot the machine is running.

> **Know the limits before you rely on it.** Windows has no standard fan-speed
> interface, so many systems will show **"n/a" for fans**. Temperatures come from
> ACPI thermal zones whose names the firmware chooses, and **Windows does not say
> which component a zone measures**, so zones are grouped under CPU, GPU or NPU
> only when the firmware's own name says so; every other zone, including any with
> an anonymous name such as `TZ01`, is listed under System. The device make and
> model are whatever the firmware reports, and some firmware leaves placeholder
> text there; the app says so instead of guessing. See
> [Sensors and limitations](docs/sensors.md) for exactly what is and is not read.

## How to get started

### Prerequisites

- **To run a published binary:** Windows 11 on x64 or ARM64, and the matching
  executable from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases).
  It is self-contained; Rust, Git, Visual Studio and the Windows SDK are not
  needed to run it.
- **To build from source:** Windows 11 on x64 or ARM64, Git, and [Rust installed
  with rustup](https://rustup.rs/). The checked-in
  [`rust-toolchain.toml`](rust-toolchain.toml) pins Rust 1.91.0 and the
  `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` targets. Rustup selects
  the pinned toolchain when you run Cargo in the repository.
  - Install Visual Studio Build Tools (or Visual Studio) with the **Desktop
    development with C++** workload and a **Windows 11 SDK** (any supported
    version). The project does not pin a Visual Studio, MSVC toolset or SDK
    release. Build x64 on Windows 11 x64 with the x64/x86 MSVC tools. If
    selecting individual components in Visual Studio 2022, choose **MSVC v143
    - VS 2022 C++ x64/x86 build tools (Latest)** for x64 and **MSVC v143 - VS
    2022 C++ ARM64/ARM64EC build tools (Latest)** for an ARM64 build. For
    another Visual Studio version, select its corresponding MSVC tools. See
    Microsoft's [Rust setup
    guide](https://learn.microsoft.com/windows/dev-environment/rust/setup) and
    the [Rustup MSVC
    prerequisites](https://github.com/rust-lang/rustup/blob/main/doc/user-guide/src/installation/windows-msvc.md).
  - ARM64 MSVC tools are required to build an ARM64 executable, including when
    cross-building from x64. Cross-building does not run the ARM64 tests;
    running those requires Windows 11 on native ARM64 hardware.
  - If `rc.exe` is not on `PATH` (for example, with a custom SDK installation),
    run the build from a Visual Studio Developer PowerShell or Command Prompt
    to expose the SDK tools.

On the first source build, rustup may download the pinned toolchain and Cargo
may fetch the locked dependencies. If they are not already cached, those
downloads require network access. The built application remains offline at
runtime.

### Build and run

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info

cargo run --release --locked --bin hardware-info
```

This builds and opens the window. Close it to return to the prompt, then run the
terminal tool for a one-shot report:

```powershell
cargo run --release --locked --bin hardware-info-cli
```

To cross-build the ARM64 release executable from x64, run:

```powershell
cargo build --release --locked --target aarch64-pc-windows-msvc
```

The ARM64 executable is in `target\aarch64-pc-windows-msvc\release\`.

For optional contributor setup and verification commands, see
[Development layout and tests](docs/development.md).

By default the window asks Windows to run it as Administrator, so **the first
launch shows a UAC prompt**. Approve it, or decline and it keeps running as a
standard user. **Settings > Run as** switches between Administrator and Standard
user immediately: the current window stays available until Windows has started
and verified its replacement. If elevation is cancelled or the replacement
fails, the current window remains open and its active mode is saved as the
next-start preference; the app attempts to preserve its other preferences too.
On a new launch, the initial window stays hidden while it switches to the
saved mode; if the switch fails or UAC is declined, it appears with an error.
If saving fails, the app reports the error. If preferences were written for the
replacement, the app attempts to restore them and reports an error if Windows
cannot restore them.
If ACPI provides no fan speed on a Surface, administrator rights may allow a
read-only query through the installed [Surface Serial Hub](docs/sensors.md#surface-serial-hub).
To try it, select **Settings > Run as > Administrator** and approve UAC.
The terminal tool never asks; run it from an elevated terminal to try the same query.

**Expected result:** the window opens while sensor readings are collected on a
background thread. The Fans and Temperatures cards show a collecting message
until the first sample arrives; slow or unavailable sensors do not delay the
window. The initial size is based on the content available at opening, so
additional readings may require scrolling.

The window shows a System card (device, CPU, GPU, NPU, architecture), a
Mainboard and BIOS card beneath it when details are available, a Fans section, a Temperatures card
that groups each thermal zone under System, CPU, GPU or NPU with a colored bar
and a value in °C, CPU, GPU and NPU cards, a Memory card, and a
"This app" card with Hardware Info's own CPU and memory use. A group with no
identified sensor is left out, a row whose value Windows or the firmware does not
supply is left out, and a component Windows does not list shows as "not
detected". The terminal tool prints the same data (minus the "This app" card),
for example (the names and values below are made up for illustration):

```text
Hardware Info 1.0.0-beta.1
Device:        Contoso Laptop 7
CPU:           Contoso Processor X1
Processors:    8 logical
GPU:           Contoso Graphics
NPU:           Contoso NPU
Architecture:  x64 (native)

Temperatures
  System
    TZ00        n/a
    TZ01    41.0 °C
    TZ02    52.5 °C
    ...
  Hottest: 52.5 °C (TZ02)
  Windows does not say which component a zone measures. A zone is listed under CPU, GPU or NPU only when its firmware name says so; the rest are System.

Fans
  ACPI fan 1  n/a
  A fan device exists, but no speed could be read through ACPI.

Central Processing Unit (CPU)
  Model:             Contoso Processor X1
  Vendor:            ContosoSilicon
  Identifier:        Contoso64 Family 6 Model 1 Stepping 2
  Cores:             8 cores, 16 threads
  Base clock:        3000 MHz
  Current clock:     3600 MHz
  Maximum clock:     4800 MHz
  L1 data:           8 × 32 KB
  L2 cache:          8 × 1 MB
  L3 cache:          16 MB
  Instruction sets:  SSE4.2, AVX, AVX2, FMA, AES, SHA

Graphics Processing Unit (GPU)
  Adapter:        Contoso Graphics
                  Manufacturer: Contoso
                  Driver version: 1.2.3
  Clock:          not collected
  Utilization:    not collected
  Memory:         not collected
  Power:          not collected
  Fan speed:      not attributed
  Firmware zone:  not found

Neural Processing Unit (NPU)
  Accelerator:    Contoso NPU
  Type:           Compute accelerator; NPU not confirmed
  ...

Memory
  Installed:  16 GB in 2 modules
  Type:       DDR5, SODIMM
  Speed:      5600 MT/s
  In use:     9.4 GB of 15.6 GB (60%)
  Modules:    2 × 8 GB, Contoso Memory CM5S8G56
```

Add `--json` for a single-line JSON document, or `--help` for usage. The release
executables are in `target\release\`; copy either one anywhere, as they are
self-contained.

## Using the window

The dashboard opens in two columns when space permits and stacks the cards
when narrowed. Hover over a blue **i** beside a heading for details such as fan
reading limitations, temperature grouping or memory accounting. Move away from
the icon and popup, or press Escape, to close it. Tab and Shift+Tab move
between information buttons; Enter or Space toggles the selected note.
With a menu open, hover over the other heading or use Left and Right to switch
menus. Moving away from the menu bar and popup dismisses the menu.

- It refreshes every second by default, follows the Windows light/dark setting,
  and scales with your display DPI. The **Settings** menu in the bar across the
  top (click it, or press F10 or Alt+S) changes those: the refresh interval
  (every second, 2 seconds or 5 seconds), the temperature unit (Celsius or
  Fahrenheit), the theme (match Windows, light or dark), whether to run as
  Administrator or a standard user (see the next bullet), and whether minimizing
  goes to the taskbar or the system tray (see the bullet after). **Reset to
  defaults** puts all five settings back and clears the saved window placement.
  The choices are remembered between runs; see
  [what is saved](docs/privacy.md#what-it-writes). The menu bar and its drop-down
  are drawn by the app, not by Windows, so they follow the theme and stay dark
  when the window is dark; with the menu open, Up, Down, Home and End move the
  selection, Enter or Space chooses it, and Escape closes it.
- After you move or resize the normal window, Hardware Info restores its last
  position and size on the next launch, fitting it within a currently available
  monitor's usable area. Maximized and minimized-to-tray states do not replace
  the saved normal bounds. Reset to defaults clears the placement; if you move
  or resize afterward, that new placement is saved.
- **Run as** switches privilege mode immediately. With Administrator (the
  default), Windows asks for consent or administrator credentials; with Standard
  user, an elevated window starts a replacement with the interactive desktop
  user's standard token. The current window remains usable until the replacement
  is verified and ready, then closes. If the restart fails or UAC is cancelled,
  the original remains open and the app attempts to save its active mode for the
  next start. On startup, the initial window stays hidden until the requested
  mode is ready or the handoff fails. Errors explain the failure, possible
  recovery steps and whether settings or replacement-process cleanup also failed.
  The "This app" card
  shows the active rights. The app starts only itself and inspects only the
  shell process token needed for a standard-user launch; see
  [Privacy](docs/privacy.md#administrator-elevation).
- **Minimize to** (Taskbar by default) chooses where the window goes when you
  minimize it. With **System tray** it leaves the taskbar and a small icon (a
  white thermometer on a blue square) is registered with Windows. Click the
  icon to restore or focus the window, or right-click it for **Show Hardware
  Info** and **Exit**. After the first minimize, the icon stays in the tray
  until you switch to **Taskbar**, reset settings or exit. The close button
  still exits.
  If the icon is missing, open **Taskbar settings > Other system tray icons**
  and turn on **Hardware Info** or **Hidden icon menu**. With both off, Windows
  can accept the icon without displaying it anywhere. Windows can remember
  different choices for copies of the executable in different folders. Older
  entries may still be listed as `hardware-info.exe`.
  You can also launch Hardware Info again with the same privileges to restore
  a window hidden in the tray instead of starting a second monitor. This works
  even when the icon can't be reached, but not for copies predating this feature.
  Sampling pauses only while minimized. If Explorer rejects the icon, including
  after a taskbar restart, the window remains accessible on the taskbar. See
  [Privacy](docs/privacy.md#system-tray-icon).
- **About** (click it, or press F1 or Alt+A) names the program and its version,
  its developer, where the source is on GitHub, its license and the privacy
  promise. The version, developer, repository and license come from the package
  manifest, so they always match the build. **Author's website (opens browser)**
  links to exactly `https://www.simondoescloud.com`: click the URL, or open About
  with the keyboard and press Enter or Space. Merely opening About does not open
  the browser. The website can see your public IP address and normal browser
  request metadata, and the browser may use its own cookies. No readings, device
  details or settings are passed to it. The GitHub address remains plain text.
- The window opens centered on the primary display, clear of the taskbar. The
  dashboard defaults to 1,080 logical pixels wide (less on smaller screens) and
  the window uses up to 90% of the available height. A vertical scrollbar
  appears only when cards or sensor warnings extend below the window. Scroll
  with it, the mouse wheel, arrow keys, Page Up/Down, Home or End.
- The **Central Processing Unit (CPU)**, **Graphics Processing Unit (GPU)**
  and **Neural Processing Unit (NPU)** cards appear together. The GPU and NPU
  cards show the device description, manufacturer, driver provider and version
  when Windows supplies them. A compute accelerator
  is not necessarily an NPU. Clock, utilization, memory, power and per-device
  fan readings are not collected by the currently supported sources. A
  firmware-labeled GPU or NPU zone is shown separately, not as a guaranteed
  device temperature. See [Sensors and limitations](docs/sensors.md#graphics-and-neural-processing-details).
- The **CPU**, **Memory** and **Mainboard and BIOS** cards show the kind of
  detail a system-information tool shows. Cores, caches and instruction sets come
  from Windows' processor topology and CPU feature checks. Installed memory and
  the mainboard and BIOS come from the firmware's SMBIOS table, of which the app
  keeps only a short list of descriptive fields (maker, model, version, sizes and
  speeds). It never reads serial numbers, asset tags, unique IDs or the computer
  or user name. The current clock and "In use" memory update live; the rest is
  read once. Windows reports only a relative class for each core, so "performance"
  and "efficiency" are inferred from it, and on hybrid processors the base clock
  Windows reports can differ from the maker's rated one. See
  [Sensors and limitations](docs/sensors.md#processor-memory-and-mainboard-details)
  for the sources and what is not shown, and
  [Privacy](docs/privacy.md#identifying-data-is-never-read) for how that is
  enforced.
- The "This app" card shows Hardware Info's own CPU use (as a share of the whole
  machine, like Task Manager) and, on one line, three memory figures in the order
  **Private / Shared / Total** (for example `5.4 MB / 15.2 MB / 20.6 MB`), all
  measured in RAM right now: **Private** is memory only this app uses (like Task
  Manager's Memory column), **Shared** is memory other programs can also use,
  and **Total** is private plus shared. The Private label and its MB value
  appear in blue when a reading is available. CPU reads "measuring" for the
  first second and after the window is restored from minimized.
- Sampling pauses while the window is minimized, so an idle window costs almost
  nothing.

## Verification status

The two-column dashboard and information popups were rendered off-screen on
x64 with synthetic readings, in both themes and at display scales from 100%
to 200%. Switching menus in both directions was exercised with simulated
mouse messages on hidden windows, not a physical mouse. The window measurements
and screenshots described below predate this layout. ARM64 was cross-built;
the app has not been run on ARM64.

The About-menu interaction observations below predate the author website link.
The new link's selection and fixed destination are covered by unit and privacy
tests; a live browser launch has not been exercised.

For the current revision, formatting, clippy, the full test suite, and x64 and
ARM64 release builds passed. These checks do not exercise live UAC consent,
cancellation, alternate-credential elevation or runtime behavior on ARM64.
Saved-placement geometry and registry behavior are unit-tested, but the live
restore behavior has not been manually exercised on Windows; no multi-monitor,
display-resolution or DPI configuration is claimed as tested.

| Area                                         | Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| x64, Windows 11                              | Built, unit/integration tested, and run on one machine: thermal zones listed, CPU, GPU and NPU named, window rendered, 0 TCP/UDP endpoints, about 5.4 MB private memory.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Temperature grouping                         | Anonymous zone names (`TZ01`...) were seen on the x64 machine, so every zone landed in System and the CPU, GPU and NPU groups were left out. The CPU, GPU and NPU assignment from firmware names is unit-tested but has **not** been seen on hardware that names its zones.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Device make and model                        | The join logic and placeholder detection are unit-tested with typical strings. A real manufacturer's make and model has **not** been seen on hardware.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| GPU and NPU names                            | Read from Windows' device list (Display and Compute accelerator classes) on the x64 machine. Other vendors' NPUs and multi-GPU systems have **not** been observed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Processor, Memory and Mainboard cards        | Run on the x64 machine through the terminal tool (text and JSON) and the window in both themes (screenshots were taken with PrintWindow). Cores, caches, clocks, instruction sets, memory modules and the mainboard and BIOS were shown and matched the machine's published specification. The SMBIOS and topology parsers are unit-tested against synthetic buffers, and tests fail if the SMBIOS reader starts reading any field outside the allowlist or any source file names identifying data. On that machine Windows reported only two core classes, so the three-class and "low-power" wording is unit-tested but unseen. Multi-socket machines, mixed memory modules and firmware without SMBIOS have **not** been observed. The ARM64 build (its instruction-set names, SMBIOS and topology readers) compiles but was **not** run. Compared with the previous commit the x64 window executable grew from 350,720 to 393,216 bytes, private memory was unchanged at about 5.5 MB, and idle CPU measured in cycles was about 20% higher (median of three alternating 30-second runs, with run-to-run spread as large as the difference). |
| ARM64                                        | Cross-compiled and linked (machine type verified); **not executed** because no ARM64 hardware was available. Release packaging cross-builds it; hosted ARM64 runners are unavailable to private repositories.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Settings menu                                | The menu is drawn by the app. Run on the x64 machine against the real window in both themes (screenshots were taken with PrintWindow, so the drop-down's shadow and rounded corners were **not** seen): F10 opened it, Up, Down, Home and End moved the highlight past the headings, Enter chose, Escape and a second F10 closed it, choosing Dark switched the bar and window at once and saved the choice, and Reset removed the registry key. Mouse clicks, hover and click-outside were exercised only with posted mouse messages because the screen was locked, so they have **not** been tried with a real mouse. Earlier runs showed 5 seconds using roughly a quarter of the cycles of 1 second over 30 s, and saved choices read back after a restart. The Settings and About drop-downs were opened with posted keys on each of the x64 machine's three monitors, which have different display scales: each opens under its bar item on the window's own monitor, at the same offset from the window once scaled.                                                                                                                      |
| About menu                                   | Run on the x64 machine against the real window in both themes (screenshots were taken with PrintWindow): F1 and Alt+A opened it, Alt+S opened Settings, F1 over an open Settings menu replaced it, Alt+A again and Escape closed it, Down and Enter chose nothing because it has nothing to choose, and a posted mouse click on the bar item opened it. A real mouse was **not** used because the screen was locked, and the text was not read by a screen reader.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Run as administrator                         | The transition decision, handoff argument validation, coordinator, cancellation, timeout, rollback and commit-failure cases are unit-tested. The Windows handoff implementation now verifies the replacement executable and its privilege token before committing settings and closing the original. **Not verified live:** UAC consent or cancellation, switching from an elevated process to the interactive shell's standard token, alternate administrator credentials, and replacement-window behavior. For the Surface fan fallback, see [Sensors and limitations](docs/sensors.md#surface-serial-hub). The ARM64 runtime was not tested.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Minimize to system tray                      | In an isolated x64 window with synthetic readings and settings writes disabled, `Shell_NotifyIconGetRect` confirmed registration across repeated minimizes, simulated clicks and a restore request. Simulated taskbar recreation re-registered the icon with the window visible or hidden; forced failure returned the hidden window to the taskbar. Switching to Taskbar, resetting settings and closing the window removed the icon. **Not verified:** actual mouse clicks, foreground activation, icon placement, an Explorer restart, elevated callbacks or ARM64 runtime behavior.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Window height, scrollbar and "This app" card | Run and screenshotted on the x64 machine at a single display scale in the light theme: the window opened at 90% of the usable height with a working scrollbar, and the card showed about 0.0 to 0.3% CPU and private, shared and total memory of about 5.4, 15.3 and 20.7 MB, which matched Windows' own working-set and private-working-set counters for the same process (20.70 and 5.39 MB) in a release build. The scrollbar uses the standard Windows control, so in the dark theme it is **not** dark-themed (that would need a library the privacy allowlist excludes), and other display scales and small screens have **not** been checked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Window position                              | The window rectangle was measured on the primary screen with the taskbar along the bottom: equal gaps above and below (128 and 129 px) and equal gaps left and right. The rule that moves it clear of a taskbar along the top, or when centering would overlap it, is unit-tested only. Other monitors always get the window on the primary screen, and no taskbar position other than the bottom has been tried.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Fan RPM reporting                            | ACPI and Surface reply parsing are unit-tested. The standard-user elevation hint was observed in terminal text and JSON. An elevated Surface query and physical fan RPM have **not** been verified.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Screen readers                               | The window is custom-drawn and exposes no accessibility tree. Use the terminal tool (`hardware-info-cli`) for accessible output.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

## Develop

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node .github/scripts/rust-coverage.cjs
```

The Rust coverage command requires `cargo-llvm-cov` 0.9.4 and the pinned
`nightly-2026-12-20` toolchain with `llvm-tools-preview`; setup and the measured
coverage scope and staged 90% line and branch targets are documented in
[Development layout and tests](docs/development.md#rust-coverage-scope-and-rollout).

For contributor checks, install a supported LTS release compatible with the
pinned linter; Node.js 26 (the current Active LTS line used by CI) is recommended.
See the [Node.js release schedule](https://nodejs.org/about/releases/).
Node.js is not needed to run Hardware Info. From the repository root, run:

```powershell
npx --yes markdownlint-cli2@0.24.2 --no-modules
node --test tests/automation
```

The first command downloads the pinned linter from npm if needed and checks
repository Markdown, including `.github/`, without modifying files. The second uses mocked GitHub responses and local fixtures; it does not update
branches or publish releases.

CI cross-lints for Windows ARM64; release packaging cross-builds but does not
run the ARM64 tests. Run `cargo test --locked` on native ARM64 before release
when a suitable CI runner is unavailable. The coverage run measures the Windows
x64 source build; it is not native ARM64 runtime validation.

| Path                      | Purpose                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/lib/`                | The `hardware_info` library both executables share: the data model, the sensor readers (`temperature.rs`, `fan.rs`, `surface_fan.rs`, `system.rs`, `device.rs`, `sampler.rs`), the processor, memory and mainboard readers (`hardware.rs`, `topology.rs`, `smbios.rs`, `live.rs`), shared presentation logic (`report.rs`) and the FFI helpers (`win.rs`).                                                                                                                                                            |
| `src/ui/`                 | The window executable `hardware-info`: the Win32 window (`window.rs`), the Settings menu's contents and layout (`menu.rs`) and its drop-down window (`menu_window.rs`), shared drawing helpers (`gdi.rs`), display decisions (`view.rs`), settings and their registry store (`settings.rs`, `settings_store.rs`), the one-time elevation relaunch (`elevation.rs`), the notification-area icon (`tray.rs`) and the program's icon drawn from shapes (`icon.rs`), and the "This app" meter (`process.rs`, `usage.rs`). |
| `src/cli/`                | The terminal executable `hardware-info-cli`: `main.rs` and the text and JSON renderers (`render.rs`).                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `src/{lib,ui,cli}/tests/` | Unit-test modules included only by their parent source files under `#[cfg(test)]`, preserving private access without adding production API.                                                                                                                                                                                                                                                                                                                                                                           |
| `tests/privacy.rs`        | Fails if a dependency, API feature, source token or imported DLL could enable network access.                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `tests/cli.rs`            | End-to-end checks of the terminal executable.                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `tests/automation/`       | Node.js test entrypoints for repository automation, separate from the scripts invoked by workflows.                                                                                                                                                                                                                                                                                                                                                                                                                   |

Saved-window placement geometry is implemented and tested in
`src/ui/placement.rs` and `src/ui/tests/placement.rs`.

The window and the terminal tool each depend on the library and never on each
other. Pure logic has `#[cfg(test)]` unit-test modules in the corresponding
`src/{lib,ui,cli}/tests/` directory; `cargo test --locked` runs them together
with the Rust integration tests. The standalone automation suite is run with
the Node.js command above. `unsafe` is confined to the thin
Windows layers (`win.rs`, the sensor and hardware readers, `window.rs`, `menu_window.rs`,
`gdi.rs`, `process.rs`, `elevation.rs`, `tray.rs`, `github_links.rs` and `settings_store.rs`), each block with a
`SAFETY` comment.

The dashboard icons are original SVGs in `src/ui/icons/`. `build.rs` accepts
only the existing 48-unit view box and one solid rounded rectangle per line,
with attributes in the order shown in the files. It embeds the layers in the
window executable. `glyph.rs` smooths the edges at the display's scale, and
`gdi.rs` caches the icons rather than redrawing the shapes on every refresh.
No SVG library, external asset or network request is needed at runtime.

Project conventions, including the privacy rules every change must respect, are
in [.github/copilot-instructions.md](.github/copilot-instructions.md). Changes are
recorded in [CHANGELOG.md](CHANGELOG.md). Engineering practices follow the shared
[simonkurtz-MSFT/best-practices](https://github.com/simonkurtz-MSFT/best-practices)
reference (a private collection; linking to it is permitted).
See [development layout and test conventions](docs/development.md) for directory
ownership, naming rules, and the complete local/CI command set.
See [release preparation and recovery](docs/releases.md) for stable and
prerelease tags and distributable assets.

The Markdownlint configuration adapts
`templates/lint/.markdownlint-cli2.jsonc` from collection commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` to the root
`.markdownlint-cli2.jsonc`: explicit globs include `.github/`, and ignores
cover this project's generated `target/` and `node_modules/` directories.
The pinned `npx` invocation downloads the exact linter version instead of using
a locally installed package, as this project has no Node dependency manifest.
For the author-link change, `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` were reviewed at collection commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. They inform `src/ui/menu.rs`,
`src/ui/github_links.rs`, `src/ui/window.rs` and `tests/privacy.rs`: existing Rust
unit tests and explicitly approved source-level privacy pins are retained rather
than adopting new tooling or copying assets.

## License

[MIT](LICENSE)
