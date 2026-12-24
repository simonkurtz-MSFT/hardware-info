# Repository instructions

Always adhere to every applicable repository style and lint rule. Run the repository's formatting, lint, test and build checks before committing or opening a pull request, fix any failures, and do not
bypass or suppress a rule without explicit approval.

For requests to evaluate or refactor this codebase, use the `refactoring-evaluator` agent when it is available. An evaluation request alone does not authorize implementation of the proposed refactors.

## Engineering priorities

Assess changes and refactoring opportunities against security, privacy, startup and runtime performance, memory footprint, and code organization, readability and testability. Preserve the privacy and
security boundaries below; do not trade them for speed or convenience.

- Keep inputs, privileges, unsafe code and resource lifetimes narrowly scoped; test boundary failures and recovery without exposing sensitive data.
- Measure startup time, runtime CPU and memory before and after performance changes where practical, using local, privacy-safe workloads. State what was measured and any limitations; do not assume an
  optimization helps.
- Prefer cohesive responsibilities, explicit ownership and small testable units. Separate pure decisions from Windows and I/O boundaries without adding abstractions solely to reduce file size or
  changing behavior unnecessarily.

## Project documentation

Keep the README and primary documentation landing page in this order:

1. **What it is:** explain the project's purpose, type and intended audience.
2. **Why use it:** describe the problem it addresses, what it does for the reader and when to use it. Keep benefits concrete and supported.
3. **How to get started:** provide required prerequisites/access, the shortest setup and first useful action, and the expected result or verification.

Put detailed architecture, reference material and contributor instructions after these answers or behind links. Preserve task-specific formats for supporting references and runbooks. Verify the
onboarding path where authorized; do not claim a command or result was tested when it was only documented.

## Documentation standard

- Document behavior that a caller or maintainer cannot safely infer from names or implementation. Explain purpose, inputs and outputs, meaningful side effects, errors and recovery, invariants,
  platform assumptions and relevant limitations.
- Add concise Rust module and public API documentation for shared types and meaningful functions. Add private docs or comments only when the role, assumptions or non-obvious behavior is not
  self-evident.
- Keep `// SAFETY:` comments adjacent to every unsafe operation and state the exact pointer, lifetime, ownership, initialization and platform requirements that make it valid. Do not weaken unsafe-code
  boundaries to simplify docs.
- Explain tests through the contract or regression they protect. Describe privacy allowlists, boundary conditions, platform-specific setup, fixtures and unavailable or denied operations where those
  details are not obvious from the test name. Do not narrate straightforward statements or repeat test names.
- Document non-obvious scripts, build settings, CI gates and configuration with purpose, inputs, outputs and failure behavior. Put maintained procedures in `docs/` rather than oversized inline
  comments.
- For new or changed behavior, update directly affected Rust/API docs, README or `docs/` text, test guidance and changelog entries in the same change. Remove or correct stale comments and do not use
  comments as a substitute for clear names or tests.
- Do not add comments to every line, invent identifiers or record hardware readings, serial numbers, asset tags, machine GUIDs, credentials or personal data in documentation. Preserve offline and
  privacy constraints.
- Review documentation for correctness as part of implementation and code review. `cargo doc --locked --no-deps` with Rustdoc warnings denied is the objective link/check gate; it does not replace
  human assessment of usefulness.
- Keep Markdown prose and headings at or below 200 characters per line. Markdownlint exempts tables and fenced code blocks and tolerates lines containing links; wrap other long prose where readability
  permits.
- For any Markdown change, follow every enabled rule in `.markdownlint-cli2.jsonc`, not just the line-length rule. Run `npx --yes markdownlint-cli2@0.24.2 --no-modules` over the configured
  repository-wide globs, including `.github`, and fix findings without suppressing or weakening rules unless the owner explicitly approves an exception.

## Privacy is a hard requirement

Hardware readings and device details must **never** leave the machine. The CLI and shared library must remain offline. The window is offline by default. Apart from the specific exceptions below, do
not add any of the following, even optionally or "just for diagnostics":

- network access or dependencies that enable it. The only permitted app request is the opt-in GitHub release check described below. No telemetry, crash reporting, license checks or other network
  traffic;
- launching processes, loading libraries dynamically or opening URLs. The owner-approved privilege handoff is confined to `src/ui/elevation.rs`: one `ShellExecuteExW` UAC launch of this executable
  with generated settings, and one `CreateProcessWithTokenW` launch of this executable using the interactive shell's standard-user token. Pin process/token inspection and intended-user settings access
  in `tests/privacy.rs`; never accept credentials or an executable path from input. Keep the separate `ShellExecuteW` browser handoff in `src/ui/github_links.rs` pinned to the explicitly approved
  destinations. `src/ui/tray.rs` may only add, set the version of and delete one icon (`Shell_NotifyIconW` and its flags), never show balloon notifications. The only other permitted Shell action is
  the explicit browser handoff below;
- persisting or exporting data beyond what the user explicitly prints. Only `src/ui/settings_store.rs` may save window settings under `HKEY_CURRENT_USER\Software\Hardware Info`: refresh interval,
  temperature unit, theme, run as, minimize to, show unavailable values (off by default), dashboard
  section order and columns, normal window position and size plus its DPI scale, and the release-check
  mode.
  Placement stores no monitor identity. Never persist readings, device details, release responses, check history or logs;
- reading data that identifies the machine, its parts or its user: serial numbers, asset tags, UUIDs, machine GUIDs, product IDs, MAC addresses and computer, user or domain names. The Processor,
  Memory and Mainboard details show specifications only. The firmware's SMBIOS table is read only in `src/lib/smbios.rs`, which takes a pinned list of descriptive fields by offset; `tests/privacy.rs`
  fails if any source names identifying data or the parser reads another field. Adding a field to that list needs the owner's approval.

### GitHub release check and links

These permissions apply only to the window. They authorize a notification, not an updater. Keep the existing guards until the corresponding feature ships.

- **Consent:** Settings may save one `ReleaseCheckMode` DWORD: `0` is Off, `1` is Release, and `2` is
  Pre-release. Only an explicit selection of Release or Pre-release enables checks. Missing,
  unreadable or invalid values and Reset to defaults mean Off. When Off, do not initialize networking
  or resolve any host. A selection takes effect at the next startup.
- **Request:** After any UAC relaunch decision, the instance that shows the window may make at most one anonymous HTTPS `GET` per startup, to exactly
  `https://api.github.com/repos/simonkurtz-MSFT/hardware-info/releases`. Use certificate validation, bounded time and response size, and a fixed, version-free User-Agent. No body, query parameters,
  cookies, credentials, redirects, pagination, retries or polling. Never send the installed version, settings, identifiers or sensor data. Do not block startup or sampling.
- **Result:** Compare published, non-draft tags locally with `CARGO_PKG_VERSION` using SemVer precedence, allowing a leading `v`. Release selects stable tags; Pre-release selects stable and
  prerelease tags.
  Ignore malformed tags and tags whose prerelease metadata disagrees with SemVer. Show a linked version only if strictly newer. A failed check is not evidence that the app is up to date. Never fetch
  assets, download or install an update, or open a browser automatically.
- **Links:** Only a deliberate click or keyboard activation may open the default browser, independently of the opt-in. About may link to `https://github.com/simonkurtz-MSFT/hardware-info` and its
  `/releases/tag/v<CARGO_PKG_VERSION>` page without probing either destination. A newer-version notice may link only to `/releases/tag/<validated-tag>` on the same repository. Construct URLs locally;
  never open a URL supplied by the response. Allow only a single SemVer tag segment, no query or fragment.
- **Author website (owner-approved exception):** About may also open exactly `https://www.simondoescloud.com`, only on a deliberate click or keyboard activation. Use the same confined browser handoff
  in `src/ui/github_links.rs`, with no arguments, query, fragment, probing or automatic launch. Do not send readings, device details or settings. Disclose that the browser makes its own request and
  the website can see its normal request metadata.

### Enforcement

Keep crate, feature, API and per-executable DLL checks in `tests/privacy.rs`. For the privilege handoff, confine process creation, process/token inspection and COM initialization to
`src/ui/elevation.rs`; confine impersonation and `RegOpenCurrentUser` to `src/ui/settings_store.rs`. Pin the exact launch targets, token verification, settings key and profile-selection path. For the
release check, confine WinHTTP (`Win32_Networking_WinHttp`, `winhttp.dll`) to `src/ui/release_check.rs` and the browser handoff to a separate `ShellExecuteW` call in `src/ui/github_links.rs` with the
`open` verb, a validated HTTPS destination (including the fixed author website exception) and no arguments. These files may contain thin FFI layers under the safety rules below. Keep the CLI import
allowlist unchanged. Test that disabled, reset and invalid settings make zero requests, that a relaunch cannot check twice, and that untrusted tags cannot change the link destination.

The owner permits the window to import the Windows `dxgi.dll` and `dxcore.dll` for GPU and NPU information. This does not permit dynamic loading, network access, reading identifying data, widening the
CLI allowlist, or enabling additional APIs or dependencies without the applicable review.

Never loosen an allowlist to make a change pass. Any widening requires explicit owner approval and a note in [docs/privacy.md](../docs/privacy.md) and the changelog. When implementing, update offline
claims in the UI and documentation and disclose GitHub's visibility of the public IP and request metadata.

## Engineering rules for this project

- Whenever creating or updating a GitHub Actions workflow, check the latest stable release of every external action and use its full, verified commit SHA with the matching release tag in a trailing
  comment. Resolve tags to commits, verify the release corresponds to the pinned SHA, and check runtime compatibility. Update stale pins consistently across all workflows; do not use floating version
  tags.
- New or changed Rust behavior needs meaningful positive tests for supported operation and negative tests for realistic invalid input, missing data, unavailable sensors, denied permissions, OS/FFI
  errors, partial initialization, cancellation or recovery where applicable. Keep test names behavior-focused and group applicable cases under clear `Positive tests` and `Negative tests` labels in
  their Rust test files. Use deterministic fixtures and safe seams around Windows boundaries; do not make tests contact the network or read identifying hardware data. Explain in contributor guidance
  when a category genuinely does not apply.
- Review the complete-source coverage report described in `docs/development.md` when available. Coverage is informational, not proof of correctness; do not narrow the eligible source set or add
  low-value tests to improve a percentage. No repository skill applies to this testing standard, so keep its focused requirements here and in the contributor guidance rather than inventing a skill
  file.
- Target Windows 11 on x64 and ARM64, built natively for each. Keep the binaries small, the memory footprint low and idle CPU near zero. The only runtime dependency is `windows-sys`; do not add crates
  without approval.
- Keep pure logic (conversion, parsing, formatting, layout decisions) in safe, platform-independent modules with unit tests. Confine `unsafe` to thin FFI layers (`src/lib/win.rs`, the Windows readers
  in `src/lib/`, and `src/ui/window.rs`, `menu_window.rs`, `gdi.rs`, `process.rs`, `elevation.rs`, `tray.rs`, `settings_store.rs` and the two GitHub-specific files permitted above), each block with a
  `// SAFETY:` comment (enforced by clippy).
- Source layout: code both executables need (sensor readers, the data model, shared presentation logic) goes in `src/lib/`; code only the window needs goes in `src/ui/`; code only the terminal tool
  needs goes in `src/cli/`. The window and the terminal tool depend on the library and never on each other.
- No kernel drivers, and no reading that needs administrator rights may be guessed. The window asks for administrator rights by default through the "Run as" setting (a coordinated restart through the
  UAC prompt); switching between Administrator and Standard user takes effect immediately. The Surface Serial Hub fallback may only query fan count and tachometer RPM through a read-only handle when
  already elevated (see `docs/sensors.md`). If a sensor needs rights it does not have, hide it by default; when unavailable values are enabled, explain why. Do not guess or fabricate readings.
  Do not load vendor or third-party libraries or DLLs to read more sensors without the owner's explicit approval of the specific library: `tests/privacy.rs` cannot vouch for code it loads.
- Validate before committing, using the same commands as CI:

  ```powershell
  cargo fmt --all -- --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  node .github/scripts/rust-coverage.cjs
  cargo build --release --locked --target aarch64-pc-windows-msvc
  ```

- Formatting uses rustfmt; whitespace follows `.editorconfig` (no trailing spaces, including Markdown).
- Run configured formatting and lint checks across their full repository scope, including unchanged files; report unavailable checks and pre-existing failures rather than silently narrowing the scope.

## Shared engineering reference

- Use [simonkurtz-MSFT/best-practices](https://github.com/simonkurtz-MSFT/best-practices) as the shared reference for engineering practices and reusable implementation assets. Consult relevant
  guidance when creating or updating project structure, automation, code, tests, infrastructure, or documentation.
- The reference repository is private. Its owner permits naming and linking to it in public repositories; keep this reference regardless of this project's visibility. That permission does not
  authorize publishing private contents, credentials, or operational configuration.
- A link does not automatically load instructions. Use authorized access or an authorized local checkout to inspect relevant guidance. If access is unavailable, report that limitation, continue with
  this repository's documented requirements where possible, and do not invent or claim compliance with unseen guidance.
- Adapt recommendations to this project's existing architecture and tooling. Preserve explicit local requirements and document intentional deviations; resolve conflicts before making consequential
  changes.
- For adopted guidance or assets, record the reviewed full collection commit, source-to-destination paths, and local adaptations. Refresh deliberately after validation; do not fetch and execute the
  latest branch or make builds depend on access to the private reference repository.

## Local development

This is a desktop application, not a browser-based project, so the local-development-server convention does not apply. Run the window with `cargo run --release --bin hardware-info` and the console
tool with `cargo run --release --bin hardware-info-cli`.

For Windows build prerequisites and MSVC troubleshooting, follow [development.md](../docs/development.md#development-prerequisites). Check the Rust host and target, installed
architecture-specific MSVC components and initialized environment before diagnosing a missing linker. When shell invocations do not share environment state, initialize MSVC and run Cargo in
the same process.

## Web discovery

Not applicable: this project is not a web app and publishes no site, so it has no `sitemap.xml` or `llms.txt`.

## Repository governance and releases

- Use the reference's GOV-001 baseline for the owner's projects: squash-only merges, automatic deletion of eligible merged branches, dependency alerts and security updates, and read-default Actions
  permissions. Preserve stronger existing controls and document justified exceptions. Inspect effective settings and feature availability; files alone do not prove GitHub enforcement.
- Follow REL-001 for canonical versions, SemVer compatibility, reviewed release notes and immutable tags. Validate the exact released revision/artifact. Never move a published tag or silently
  overwrite release assets. The canonical version is `version` in `Cargo.toml`.
- Obtain explicit approval before remote settings/ruleset changes, enabling paid features, tag creation/push, releases, or package/cloud publication. A request for local adoption is not blanket
  administration consent.
- Maintain `CHANGELOG.md` in Keep a Changelog format in the same change for notable behavior or policy changes. Use `Unreleased` and the appropriate Added, Changed, Deprecated, Removed, Fixed or
  Security category; do not invent releases, dates or successful validation. Order section headings consistently as Added, Changed, Deprecated, Removed, Fixed, Security, skipping
  categories that have no entries.
