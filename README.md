# Hardware Info

Hardware Info is a native Windows 11 application and terminal tool for viewing local CPU, GPU, NPU, memory,
mainboard, battery, storage, display, network adapter, Bluetooth radio, optical drive, temperature and fan information. The
window presents network adapters, Bluetooth radios and optical drives in dedicated cards, and includes external disks that
Windows exposes as disk interfaces. It supports x64 and ARM64 and requires no drivers or account.

[![Hardware Info window showing system, CPU, GPU, NPU, fan and temperature information][screenshot]][screenshot-page]

[screenshot]: https://github.com/simonkurtz-MSFT/hardware-info/raw/main/assets/Hardware%20Info%201.1.0-beta.1.png
[screenshot-page]: https://github.com/simonkurtz-MSFT/hardware-info/blob/main/assets/Hardware%20Info%201.1.0-beta.1.png

*Hardware Info 1.1.0-beta.1 on Windows ARM64, in light theme. Available sensors and readings vary by device. Select the image to view it at full size.*

## Why use it

**Hardware Info is privacy focused** The app reports local hardware details without any telemetry. Hardware readings stay on the computer. Release checks offer Off, Release and Pre-release; Off is
the default and a channel must be explicitly selected. See [Privacy](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/privacy.md) for all enforced boundaries; release ZIPs include
`privacy.txt` for offline reading.

**100% free and open-source software (FOSS)** Review its code, expand upon it, and compile it from scratch.

**Performant and memory-safe** Rust powers this application. It uses minimal CPU and memory (~ 6 MB).

## Get started

Download a matching Windows executable from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases). To build from source, install Rust with rustup and Visual Studio C++ Build Tools
with the MSVC tools for your architecture and a Windows SDK; see [development prerequisites](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/development.md#development-prerequisites).

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
cargo run --release --locked --bin hardware-info
```

The window opens after the build completes.

The release executables are named `Hardware Info.exe` and `Hardware Info CLI.exe`. Windows may show the extension depending on Explorer settings; shortcuts can use either application name.

The downloaded executables are not code-signed. Windows may warn that the publisher is unknown. A malware or potentially unwanted software detection is a different warning: do not bypass it;
record the detection name and product and investigate it. Signing Windows releases requires a code-signing certificate. An application has been submitted to SignPath Foundation for code signing.

Requirements and source-build details are in [Development layout and tests](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/development.md). For the window and terminal interfaces,
including keyboard behavior and output examples, see the [User guide](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/user-guide.md).

The default launch asks for Administrator access and can continue as a standard user. Elevation is only a sensor-access and privilege handoff; declining UAC does not prevent the app from opening.

## Project documentation

- [User guide](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/sensors.md) - supported readings and honest unavailable states.
- [Privacy](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/privacy.md) - local-only behavior and permitted release checks and browser links.
- [Development layout and tests](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/development.md) - architecture, test conventions and validation commands.
- [Contributing](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/CONTRIBUTING.md) - discuss changes in an issue before submitting a pull request.
- [Releases](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/releases.md) - preparation, tagging and publication.
- [Changelog](https://github.com/simonkurtz-MSFT/hardware-info/blob/main/CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
