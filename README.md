# Hardware Info

Hardware Info is a native Windows 11 app and terminal tool for checking
CPU, GPU, NPU, memory, mainboard, temperature and fan information. It supports
x64 and ARM64 and needs no account or drivers.

## Why use it

Hardware readings stay on the computer. The app sends no telemetry, and the
terminal tool remains offline. Release checks are off by default and require
explicit opt-in. See [Privacy](docs/privacy.md) for the enforced boundaries.

Windows does not provide a universal mapping for fan speeds or component
temperatures. When a reading is unavailable or ambiguous, Hardware Info shows
it as unavailable instead of guessing. See
[Sensors and limitations](docs/sensors.md).

## Get started

Download a Windows build that matches your system architecture from
[Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases), or build
it locally:

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
cargo run --release --locked --bin hardware-info
```

The release window executable is named `Hardware Info.exe`. Windows may show
the extension depending on Explorer settings; a shortcut can be named
`Hardware Info`.

Find prerequisites and source-build details in
[Development layout and tests](docs/development.md). For window and terminal
usage, including keyboard shortcuts and output examples, see the
[User guide](docs/user-guide.md).

By default, the window asks for Administrator access but can continue as a
standard user. Elevation is only a sensor-access and privilege handoff;
declining the UAC prompt does not prevent the app from opening.

The window opens while sensor readings are collected in the background. Fans
and Temperatures show a collecting state until the first sample arrives.
Additional readings may require scrolling after the window finishes sizing.

## Project documentation

- [User guide](docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](docs/sensors.md) - supported readings and honest
  unavailable states.
- [Privacy](docs/privacy.md) - local-only behavior and permitted release checks
  and browser links.
- [Development layout and tests](docs/development.md) - architecture, test
  conventions and validation commands.
- [Releases](docs/releases.md) - preparation, tagging and publication.
- [Changelog](CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
