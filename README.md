# Hardware Info

Hardware Info is a native Windows 11 application and terminal tool for viewing local display, CPU,
GPU, NPU, memory, mainboard, battery, storage, temperature and fan information. It supports x64 and
ARM64 and requires no drivers or account.

## Why use it

The app reports local hardware details without telemetry, and the terminal remains offline. Hardware readings stay on the computer. Release checks are disabled by default and must be explicitly
enabled. See [Privacy](docs/privacy.md) for the enforced boundaries.

Windows does not provide a universal fan-speed or component-temperature mapping. When data is unavailable or ambiguous, Hardware Info shows it as unavailable instead of guessing. See
[Sensors and limitations](docs/sensors.md).

The window also shows supported live GPU/NPU metrics through DXCore. The terminal remains offline and reports names and details without those live metrics.

## Get started

Download a matching Windows executable from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases), or build from source:

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
cargo run --release --locked --bin hardware-info
```

The release executables are named `Hardware Info.exe` and `Hardware Info CLI.exe`. Windows may show the extension depending on Explorer settings; shortcuts can use either application name.

Requirements and source-build details are in [Development layout and tests](docs/development.md). For the window and terminal interfaces, including keyboard behavior and output examples, see the
[User guide](docs/user-guide.md).

The default launch asks for Administrator access and can continue as a standard user. Elevation is only a sensor-access and privilege handoff; declining UAC does not prevent the app from opening.

The window opens while sensor readings are collected in the background. Fans and Temperatures show a collecting message until the first sample arrives; additional readings may require scrolling after
the initial window sizing.
Numbers in the window and terminal text follow Windows regional separators; JSON keeps locale-independent numeric values.

## Project documentation

- [User guide](docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](docs/sensors.md) - supported readings and honest unavailable states.
- [Privacy](docs/privacy.md) - local-only behavior and permitted release checks and browser links.
- [Development layout and tests](docs/development.md) - architecture, test conventions and validation commands.
- [Releases](docs/releases.md) - preparation, tagging and publication.
- [Changelog](CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
