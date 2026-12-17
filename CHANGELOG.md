# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Native Windows 11 window (x64 and ARM64) showing temperatures and fan speeds,
  with light/dark theme, per-monitor DPI scaling, scrolling, and sampling that
  pauses while minimized.
- `hardware-info-cli` terminal tool with text and `--json` output.
- Temperatures from the ACPI thermal-zone performance counters, requiring no
  administrator rights or driver.
- Fan speed from standard ACPI fan devices, shown as unavailable when the
  firmware reports none.
- Temperatures grouped under System, CPU, GPU and NPU in the window and in the
  terminal text, with a `group` field per sensor in `--json`. A zone is placed
  under CPU, GPU or NPU only when its firmware name says so; everything else is
  System, and a group with no identified sensor says "no sensor identified"
  because Windows does not report which component a zone measures.
- Privacy guardrails in `tests/privacy.rs`: crate allowlist, forbidden
  `windows-sys` features, forbidden source APIs and an import-table allowlist for
  both executables, with documentation in `docs/privacy.md`.
- Device make and model, GPU names and NPU names, shown in a new System card in
  the window and in the text and `--json` output of `hardware-info-cli`. They are
  read from the firmware registry key and the Windows `Display` and
  `ComputeAccelerator` device classes using libraries the app already imports, so
  the privacy allowlists are unchanged. A component Windows does not list is
  shown as "not detected", and firmware placeholder text is flagged as such.
- CI for Windows x64 (format, lint, test, build) and an ARM64 cross-build, and
  Dependabot with an eight-day cooldown.
