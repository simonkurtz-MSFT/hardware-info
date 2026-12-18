# Repository instructions

## Project documentation

Keep the README and primary documentation landing page in this order:

1. **What it is:** explain the project's purpose, type and intended audience.
2. **Why use it:** describe the problem it addresses, what it does for the reader
   and when to use it. Keep benefits concrete and supported.
3. **How to get started:** provide required prerequisites/access, the shortest
   setup and first useful action, and the expected result or verification.

Put detailed architecture, reference material and contributor instructions after
these answers or behind links. Preserve task-specific formats for supporting
references and runbooks. Verify the onboarding path where authorized; do not
claim a command or result was tested when it was only documented.

## Privacy is a hard requirement

This application reads local hardware sensors and must **never** communicate
off the machine. Do not add any of the following, even optionally or "just for
diagnostics":

- network access of any kind (sockets, HTTP, DNS, update checks, telemetry,
  crash reporting, license checks), or any dependency that brings it in;
- launching other processes, loading libraries dynamically, or opening URLs. The
  one owner-approved exception is the window's "Run as" setting: a single
  `ShellExecuteW` call in `src/ui/elevation.rs` that asks Windows (the UAC
  prompt) to relaunch this same executable elevated, with the `runas` verb, its
  own path and no arguments. `tests/privacy.rs` pins that call and rejects any
  other process launch or Shell API use. Never extend it to run anything else;
  the one other Shell API use is the notification-area icon behind the "Minimize
  to" setting: `src/ui/tray.rs` may import only the names that add, set the
  version of and delete one icon (`Shell_NotifyIconW` and its flags), never show
  balloon notifications, and `tests/privacy.rs` pins that list;
- persisting or exporting data beyond what the user explicitly prints. The one
  owner-approved exception is the window's five settings (refresh interval,
  temperature unit, theme, run as, minimize to), saved by `src/ui/settings_store.rs` under
  `HKEY_CURRENT_USER\Software\Hardware Info`; `tests/privacy.rs` confines every
  registry or file write to that file. Never persist readings or device details;
- reading data that identifies the machine, its parts or its user: serial
  numbers, asset tags, UUIDs, machine GUIDs, product IDs, MAC addresses and
  computer, user or domain names. The Processor, Memory and Mainboard details
  show specifications only. The firmware's SMBIOS table is read only in
  `src/lib/smbios.rs`, which takes a pinned list of descriptive fields by
  offset; `tests/privacy.rs` fails if any source names identifying data or the
  parser reads another field. Adding a field to that list needs the owner's
  approval.

`tests/privacy.rs` enforces this: it allowlists crates in `Cargo.lock`, forbids
network `windows-sys` features, scans `src/` for forbidden APIs, and parses each
built executable's import table against an allowlist of system DLLs. Never loosen
an allowlist to make a change pass. Widening one is a privacy decision that needs
the owner's explicit approval and a note in [docs/privacy.md](../docs/privacy.md)
and the changelog.

## Engineering rules for this project

- Target Windows 11 on x64 and ARM64, built natively for each. Keep the binaries
  small, the memory footprint low and idle CPU near zero. The only runtime
  dependency is `windows-sys`; do not add crates without approval.
- Keep pure logic (conversion, parsing, formatting, layout decisions) in safe,
  platform-independent modules with unit tests. Confine `unsafe` to thin FFI
  layers (`src/lib/win.rs`, the Windows readers in `src/lib/`, and
  `src/ui/window.rs`, `menu_window.rs`, `gdi.rs`, `process.rs`, `elevation.rs`,
  `tray.rs` and `settings_store.rs`), each block with a
  `// SAFETY:` comment (enforced by clippy).
- Source layout: code both executables need (sensor readers, the data model,
  shared presentation logic) goes in `src/lib/`; code only the window needs goes
  in `src/ui/`; code only the terminal tool needs goes in `src/cli/`. The
  window and the terminal tool depend on the library and never on each other.
- No kernel drivers, and no reading that needs administrator rights may be
  guessed. The window asks for administrator rights by default through the
  "Run as" setting (UAC prompt, applied at the next start). The Surface Serial
  Hub fallback may only query fan count and tachometer RPM through a read-only
  handle when already elevated (see `docs/sensors.md`). If a sensor needs
  rights it does not have, show the value as unavailable and explain why; do not
  guess or fabricate readings. Do not load vendor or third-party libraries or
  DLLs to read more sensors without the owner's explicit approval of the specific
  library: `tests/privacy.rs` cannot vouch for code it loads.
- Validate before committing, using the same commands as CI:

  ```powershell
  cargo fmt --all -- --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  cargo build --release --locked --target aarch64-pc-windows-msvc
  ```

- Formatting uses rustfmt; whitespace follows `.editorconfig` (no trailing
  spaces, including Markdown).

## Shared engineering reference

- Use [simonkurtz-MSFT/best-practices](https://github.com/simonkurtz-MSFT/best-practices)
  as the shared reference for engineering practices and reusable implementation
  assets. Consult relevant guidance when creating or updating project structure,
  automation, code, tests, infrastructure, or documentation.
- The reference repository is private. Its owner permits naming and linking to
  it in public repositories; keep this reference regardless of this project's
  visibility. That permission does not authorize publishing private contents,
  credentials, or operational configuration.
- A link does not automatically load instructions. Use authorized access or an
  authorized local checkout to inspect relevant guidance. If access is unavailable,
  report that limitation, continue with this repository's documented requirements
  where possible, and do not invent or claim compliance with unseen guidance.
- Adapt recommendations to this project's existing architecture and tooling.
  Preserve explicit local requirements and document intentional deviations;
  resolve conflicts before making consequential changes.
- For adopted guidance or assets, record the reviewed full collection commit,
  source-to-destination paths, and local adaptations. Refresh deliberately after
  validation; do not fetch and execute the latest branch or make builds depend
  on access to the private reference repository.

## Local development

This is a desktop application, not a browser-based project, so the
local-development-server convention does not apply. Run the window with
`cargo run --release --bin hardware-info` and the console tool with
`cargo run --release --bin hardware-info-cli`.

## Web discovery

Not applicable: this project is not a web app and publishes no site, so it has no
`sitemap.xml` or `llms.txt`.

## Repository governance and releases

- Use the reference's GOV-001 baseline for the owner's projects: squash-only
  merges, automatic deletion of eligible merged branches, dependency alerts and
  security updates, and read-default Actions permissions. Preserve stronger
  existing controls and document justified exceptions. Inspect effective settings
  and feature availability; files alone do not prove GitHub enforcement.
- Follow REL-001 for canonical versions, SemVer compatibility, reviewed release
  notes and immutable tags. Validate the exact released revision/artifact.
  Never move a published tag or silently overwrite release assets. The canonical
  version is `version` in `Cargo.toml`.
- Obtain explicit approval before remote settings/ruleset changes, enabling paid
  features, tag creation/push, releases, or package/cloud publication. A request
  for local adoption is not blanket administration consent.
- Maintain `CHANGELOG.md` in Keep a Changelog format in the same change for
  notable behavior or policy changes. Use `Unreleased` and the appropriate
  Added, Changed, Deprecated, Removed, Fixed or Security category; do not invent
  releases, dates or successful validation.
