# Hardware Info

Hardware Info is a native Windows 11 app and terminal tool for inspecting your computer's hardware.
It supports x64 and ARM64 without an account or added drivers.

[![Hardware Info window showing system, CPU, GPU, NPU, fan and temperature information][screenshot]][screenshot-page]

[screenshot]: https://github.com/simonkurtz-MSFT/hardware-info/raw/main/assets/Hardware%20Info%201.1.0-beta.1.png
[screenshot-page]: https://github.com/simonkurtz-MSFT/hardware-info/blob/main/assets/Hardware%20Info%201.1.0-beta.1.png

*Hardware Info 1.1.0-beta.1 on Windows ARM64, in light theme. Available sensors and readings vary by device. Select the image to view it at full size.*

## Why use it

Check temperatures and fan speeds, identify components such as your CPU, GPU, storage,
and network adapters, or inspect battery status. The dashboard has dedicated network,
Bluetooth and optical drive cards and includes external disks that Windows exposes as
disk interfaces. Use the dashboard for a live view or the terminal tool for a one-time
report. Available readings depend on the hardware.

Hardware readings stay on your computer. There is no telemetry, and release checks
are off unless you select Release or Pre-release. Release ZIPs include `privacy.txt`
for offline reading.

## Get started

Download the Windows x64 or ARM64 ZIP from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases)
and extract it. Open **Hardware Info.exe** to see the dashboard, or run
**Hardware Info CLI.exe** in a terminal to print a report. The window asks for
administrator access by default but can continue as a standard user.

Release executables are not code-signed, so Windows may report an unknown publisher.
If security software flags the download as malware or potentially unwanted software,
do not bypass it. See the [user guide](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/user-guide.md) for app and terminal usage.

## Contribute

Clone the repository and open the checkout:

```shell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
```

**Windows:** In PowerShell 7.3+, run this if you don't already have MSVC and the Windows SDK:

```powershell
.\start.ps1 install-build-tools
```

Then install [Rust with rustup](https://www.rust-lang.org/tools/install), reopen
PowerShell, and prepare the checkout and open the dashboard:

```powershell
.\start.ps1 setup
.\start.ps1 run
```

**Linux:** Install rustup and Bash. On APT- or DNF-based systems, the first command
below installs the native C toolchain and `setsid` (util-linux) if needed. Then
prepare the checkout and run the portable library checks:

```bash
bash start.sh install-build-tools
bash start.sh setup
bash start.sh validate
```

For an existing Visual Studio installation or a different Linux package manager,
see [Build tools](docs/developer-cli.md#build-tools). The Windows app does not run on Linux.

`setup` prepares the pinned native Rust toolchain and fetches locked dependencies.
No Node.js is needed for the Developer CLI or normal Rust work. Run `.\start.ps1`
or `bash start.sh` without arguments in a terminal to open the interactive menu,
or pass `help` for the full list of scriptable commands.

## Project documentation

- [User guide](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/sensors.md) - supported readings and honest unavailable states.
- [Privacy](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/privacy.md) - local-only behavior and permitted release checks and browser links.
- [Development layout and tests](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/development.md) - architecture, test conventions and validation commands.
- [Developer CLI](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/developer-cli.md) - contributor setup, package checks and Windows/Linux validation workflows.
- [Contributing](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/CONTRIBUTING.md) - discuss changes in an issue before submitting a pull request.
- [Releases](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/releases.md) - preparation, tagging and publication.
- [Changelog](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
