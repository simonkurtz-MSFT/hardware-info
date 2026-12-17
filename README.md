# Hardware Info

## What it is

A tiny, native Windows 11 app that shows your computer's **temperatures and fan
speeds**, plus the **device make and model and the CPU, GPU and NPU names**, in a
small window or as text/JSON in a terminal. It is built for x64 and ARM64, is a
few hundred kilobytes, and uses a few megabytes of memory.

**It never touches the network.** There is no telemetry, no update check, no
account and no cloud. Everything is read locally and shown on screen.

## Why use it

Monitoring tools often bundle drivers, services, ads or phone-home behavior. This
one only reads what Windows already exposes to any user, needs no administrator
rights and no kernel driver, and its privacy rules are enforced by automated tests
(see [Privacy](docs/privacy.md)), so you can verify them yourself.

Use it when you want a quick, trustworthy look at how hot the machine is running.

> **Know the limits before you rely on it.** Windows has no standard fan-speed
> interface, so many systems, including the Surface laptop this was developed on,
> will show **"n/a" for fans**. Temperatures come from ACPI thermal zones whose
> names the firmware chooses, and **Windows does not say which component a zone
> measures**, so zones are grouped under CPU, GPU or NPU only when the firmware's
> own name says so; every other zone is listed under System. On the development
> machine none are named, so all appear under System. The device
> make and model are whatever the firmware reports, and some firmware leaves
> placeholder text there; the app says so instead of guessing. See
> [Sensors and limitations](docs/sensors.md) for exactly what is and is not read.

## How to get started

You need Windows 11 (x64 or ARM64), [Rust via rustup](https://rustup.rs), and the
Visual Studio Build Tools with the **Desktop development with C++** workload (add
the **ARM64 build tools** component to build for ARM64 from an x64 PC).

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info

cargo run --release --bin hardware-info        # the window
cargo run --release --bin hardware-info-cli    # a one-shot report in the terminal
```

The first build downloads the pinned Rust toolchain (`rust-toolchain.toml`) and the
single dependency, then compiles in under a minute.

**Expected result:** the window opens with a System card (device, CPU, GPU, NPU,
architecture), then a Temperatures card that groups each thermal zone under
System, CPU, GPU or NPU with a colored bar and a value in °C, a "Hottest"
summary, and a Fans section. A component Windows does not list shows as "not
detected", and a group with no identified sensor says so. The terminal tool
prints the same data, for example:

```text
Hardware Info 0.1.0
Device:        874_GOA Product Name DV
               Placeholder from firmware, not a real model.
CPU:           Intel(R) Core(TM) Ultra 7 165U
Processors:    14 logical
GPU:           Intel(R) Graphics
NPU:           Intel(R) AI Boost
Architecture:  x64 (native)

Temperatures
  System  Hottest 64.1 °C
    TPOL        n/a
    TZ01    54.6 °C
    TZ02    63.6 °C
    ...
  CPU     no sensor identified
  GPU     no sensor identified
  NPU     no sensor identified
  Hottest: 63.6 °C (TZ07)
  Windows does not say which component a zone measures. A zone is listed under CPU, GPU or NPU only when its firmware name says so; the rest are System.

Fans
  ACPI fan 1  n/a
  A fan device exists, but its firmware does not report a speed.
```

Add `--json` for a single-line JSON document, or `--help` for usage. The release
executables are in `target\release\`; copy either one anywhere, as they are
self-contained.

### Build for ARM64

```powershell
cargo build --release --target aarch64-pc-windows-msvc
```

The ARM64 executables are in `target\aarch64-pc-windows-msvc\release\`. See the
[verification status](#verification-status) for what has and has not been run.

## Using the window

- It refreshes every second, follows the Windows light/dark setting, and scales
  with your display DPI.
- Scroll with the mouse wheel, arrow keys, Page Up/Down, Home and End.
- Sampling pauses while the window is minimized, so an idle window costs almost
  nothing.

## Verification status

| Area | Status |
| --- | --- |
| x64 on an Intel Core Ultra 7 165U laptop, Windows 11 | Built, unit/integration tested, and run: 13 thermal zones listed (11 with valid readings), CPU, GPU ("Intel(R) Graphics") and NPU ("Intel(R) AI Boost") named, window rendered, 0 TCP/UDP endpoints, about 6 MB private memory. |
| Temperature grouping | On the development machine every zone has an anonymous name (`TZ01`...), so all land in System and CPU, GPU and NPU show "no sensor identified". The CPU, GPU and NPU assignment from firmware names is unit-tested but has **not** been seen on hardware that names its zones. |
| Device make and model | On the development machine the firmware reports template text ("874_GOA Product Name DV"), which the app flags as a placeholder. A real make and model has **not** been seen on hardware; the join logic is unit-tested with typical strings. |
| GPU and NPU names | Read from Windows' device list (Display and Compute accelerator classes) on the x64 machine above. Other vendors' NPUs and multi-GPU systems have **not** been observed. |
| ARM64 | Cross-compiled and linked (machine type verified); **not executed** because no ARM64 hardware was available. CI cross-builds it but hosted ARM64 runners are unavailable to private repositories. |
| Fan RPM reporting | Plumbing verified on hardware that exposes a fan device without a speed. The RPM parser is unit-tested against ACPI-specification buffers; it has **not** been seen returning a real RPM. |
| Screen readers | The window is custom-drawn and exposes no accessibility tree. Use the terminal tool (`hardware-info-cli`) for accessible output. |

## Develop

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

| Path | Purpose |
| --- | --- |
| `src/model.rs`, `device.rs`, `temperature.rs`, `fan.rs`, `report.rs`, `view.rs` | Pure logic with unit tests: units, parsing, formatting, display decisions. |
| `src/win.rs`, `system.rs`, `sampler.rs`, `ui.rs` | Windows-specific code; `unsafe` is confined here, each block with a `SAFETY` comment. |
| `src/main.rs` | The window executable. |
| `src/bin/cli.rs` | The terminal executable. |
| `tests/privacy.rs` | Fails if a dependency, API feature, source token or imported DLL could enable network access. |
| `tests/cli.rs` | End-to-end checks of the terminal executable. |

Project conventions, including the privacy rules every change must respect, are
in [.github/copilot-instructions.md](.github/copilot-instructions.md). Changes are
recorded in [CHANGELOG.md](CHANGELOG.md). Engineering practices follow the shared
[simonkurtz-MSFT/best-practices](https://github.com/simonkurtz-MSFT/best-practices)
reference (a private collection; linking to it is permitted).

## License

[MIT](LICENSE)