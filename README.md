# Hardware Info

Hardware Info is a native Windows 11 app and terminal tool for inspecting your computer's hardware.
It supports x64 and ARM64 without an account or added drivers.

[![Hardware Info window showing system, CPU, GPU, NPU, fan and temperature information](assets/Hardware%20Info%201.1.0-beta.1.png)](assets/Hardware%20Info%201.1.0-beta.1.png)

*Hardware Info 1.1.0-beta.1 on Windows ARM64, in light theme. Available sensors and readings vary by device. Select the image to view it at full size.*

## Why use it

Check temperatures and fan speeds, identify components such as your CPU, GPU, storage,
and network adapters, or inspect battery status. Use the dashboard for a live view
or the terminal tool for a one-time report. Available readings depend on the hardware.

Hardware readings stay on your computer. There is no telemetry, and release checks
are off unless you opt in. The Rust source is available under the MIT license.

## Get started

Download the Windows x64 or ARM64 ZIP from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases)
and extract it. Open **Hardware Info.exe** to see the dashboard, or run
**Hardware Info CLI.exe** in a terminal to print a report. The window asks for
administrator access by default but can continue as a standard user.

Release executables are not code-signed, so Windows may report an unknown publisher.
If security software flags the download as malware or potentially unwanted software,
do not bypass it. See the [user guide](docs/user-guide.md) for app and terminal usage.

## Contribute

Clone the repository and open the checkout:

```shell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
```

**Windows:** Install [Rust with rustup](https://www.rust-lang.org/tools/install),
PowerShell 7.3+, and the [MSVC build tools and Windows SDK](docs/development.md#development-prerequisites)
for your architecture. Then prepare the checkout and open the dashboard:

```powershell
.\start.ps1 setup
.\start.ps1 run
```

**Linux:** Install rustup, Bash, a native C linker, and `setsid` (util-linux).
Then prepare the checkout and run the portable library checks. The Windows app
does not run on Linux.

```bash
bash start.sh setup
bash start.sh validate
```

`setup` prepares the pinned native Rust toolchain and fetches locked dependencies.
No Node.js is needed for the Developer CLI or normal Rust work. Use
`.\start.ps1 help` or `bash start.sh help` for more commands, including `validate` on Windows.

## Project documentation

- [User guide](docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](docs/sensors.md) - supported readings and honest unavailable states.
- [Privacy](docs/privacy.md) - local-only behavior and permitted release checks and browser links.
- [Development layout and tests](docs/development.md) - architecture, test conventions and validation commands.
- [Developer CLI](docs/developer-cli.md) - contributor setup, package checks and Windows/Linux validation workflows.
- [Releases](docs/releases.md) - preparation, tagging and publication.
- [Changelog](CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
