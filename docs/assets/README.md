# README application visual

`hardware-info-window.png` is a representative fixture rendered with the application's own
window drawing and layout code. It uses non-device values such as `Fixture processor`,
`Fixture display adapter`, `Fixture mainboard`, `44.0 C`, `72.0 C`, `38.0 C` and
`1700 RPM`. These values are intentionally labeled as fixtures and must not be interpreted
as readings from the capture machine.

Capture context:

- Application revision: use the current commit rendered in `Cargo.toml` version `1.0.0`.
- Platform: Windows 11 x64.
- Theme: application light theme.
- DPI: 96 DPI logical capture; the fixture is 1080 x 560 pixels.
- Sensor data: synthetic test fixtures only, with unavailable values shown.
- Personal data: no machine identifiers, user names, private paths or credentials are present.

To refresh the visual, run the ignored synthetic export test:

```powershell
cargo test --locked --bin hardware-info export_synthetic_readme_fixture -- --ignored --nocapture
```

Convert `docs/assets/hardware-info-window.bmp` to PNG, verify the fixture labels and remove
the BMP. The export test must remain fixture-only and must not read or record live hardware,
settings or identifying system data.
