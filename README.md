# Hardware Info

Hardware Info is a native Windows 11 application and terminal tool for viewing information such as local CPU,
GPU, NPU, memory, mainboard, battery, storage, display, and temperature and fan information. It supports x64 and
ARM64 and requires no drivers or account.

<picture>
  <img alt="Hardware Info dashboard fixture showing system, processor, GPU, NPU, mainboard, battery, fan, and temperature sections"
       src="docs/assets/hardware-info-window.png">
</picture>

*Representative fixture: the application window uses clearly labeled fixture values; it does not claim that these readings or components are present on every device.*

## Why use it

**Hardware Info is privacy focused** The app reports local hardware details without any telemetry. Hardware readings stay on the computer. The optional release checks are disabled by default
and must be explicitly enabled. See [Privacy](docs/privacy.md) for all enforced boundaries.

**100% free and open-source software (FOSS)** Review its code, expand upon it, and compile it from scratch.

**Performant and memory-safe** Rust powers this application. It uses minimal CPU and memory (~ 6 MB).

## Get started

Download a matching Windows executable from [Releases](https://github.com/simonkurtz-MSFT/hardware-info/releases), or build from source:

```powershell
git clone https://github.com/simonkurtz-MSFT/hardware-info.git
cd hardware-info
cargo run --release --locked --bin hardware-info
```

The release executables are named `Hardware Info.exe` and `Hardware Info CLI.exe`. Windows may show the extension depending on Explorer settings; shortcuts can use either application name.

The downloaded executables are not code-signed. Windows may warn that the publisher is unknown. A malware or potentially unwanted software detection is a different warning: do not bypass it;
record the detection name and product and investigate it. Signing Windows releases requires a code-signing certificate.

Requirements and source-build details are in [Development layout and tests](docs/development.md). For the window and terminal interfaces, including keyboard behavior and output examples, see the
[User guide](docs/user-guide.md).

The default launch asks for Administrator access and can continue as a standard user. Elevation is only a sensor-access and privilege handoff; declining UAC does not prevent the app from opening.

## Project documentation

- [User guide](docs/user-guide.md) - window and terminal usage.
- [Sensors and limitations](docs/sensors.md) - supported readings and honest unavailable states.
- [Privacy](docs/privacy.md) - local-only behavior and permitted release checks and browser links.
- [Development layout and tests](docs/development.md) - architecture, test conventions and validation commands.
- [Releases](docs/releases.md) - preparation, tagging and publication.
- [Changelog](CHANGELOG.md) - notable behavior and policy changes.

## License

Hardware Info is licensed under the [MIT License](LICENSE).
