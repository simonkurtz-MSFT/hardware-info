# Development layout and tests

## Development prerequisites

After installing the operating-system prerequisites, run `.\start.ps1 setup` on Windows or `bash start.sh setup` on Linux. That prepares the pinned native Rust toolchain and locked dependencies.
See the [Developer CLI guide](developer-cli.md) for help, cross-target setup, package checks and network behavior. The setup scripts are contributor tooling, not part of the distributed app.

Use Windows 11 on x64 or ARM64 to build and run the app. Install [Rust with rustup](https://www.rust-lang.org/tools/install); `rust-toolchain.toml` pins the Rust toolchain.
The Developer CLI uses PowerShell 7.3+ on Windows, or Bash and `setsid` (util-linux) with a native linker for Linux library work.
Install Node.js/npm only for the separate automation and Markdown checks. CI uses Node.js 26.

If the native toolchain is missing, use [`install-build-tools`](developer-cli.md#build-tools). This separate command can install Build Tools and the Windows SDK via WinGet, or native Linux packages
via APT or DNF. It is not called by `setup` or `validate`.

Install Visual Studio or [Build Tools for Visual Studio](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio) with the C++ build tools and a Windows SDK. In Visual Studio
Installer, choose **Modify** and select **Desktop development with C++** (or the C++ build tools workload for Build Tools). Under **Individual components**, select:

- The latest MSVC x64/x86 build tools for x64 builds.
- The latest MSVC ARM64/ARM64EC build tools for ARM64 builds, including native ARM64 development and x64-to-ARM64 cross-builds. The x64/x86 component alone is not sufficient.
- A Windows SDK with headers and libraries for the target architectures.

Component names vary by Visual Studio version. See Microsoft's [Build Tools component list](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools) and
[ARM64 toolchain guidance](https://learn.microsoft.com/en-us/visualstudio/install/visual-studio-on-arm-devices). Adding components changes the machine and may require administrator approval.
For optional coverage tooling and MSIX prerequisites, see [Local and CI commands](#local-and-ci-commands).

### Verify and troubleshoot MSVC

In the repository, inspect `rustc -vV` for its host triple and run `rustup target list --installed`. Native ARM64 development needs an ARM64 Rust host toolchain as well as an ARM64 MSVC target;
cross-compilation also needs a linker for the chosen target. The build script runs on the Rust host even when building another target. A successful cross-build is not a native runtime test.

Rust may find MSVC automatically. If it reports `link.exe` missing, first check both the installed architecture-specific components and the command environment rather than assuming Visual Studio
is absent. For an explicit setup, locate the installation from PowerShell:

```powershell
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
& $vswhere -all -products '*' -property installationPath
```

If `vswhere.exe` or an installation is absent, install the prerequisites above. After adding missing components, start a new command prompt. In **Command Prompt**, substitute the installation path
reported above and initialize the native toolchain, using `arm64` on ARM64 or `amd64` on x64:

```cmd
call "<Visual Studio installation path>\VC\Auxiliary\Build\vcvarsall.bat" arm64
where link
where cl
rustc -vV
cargo build --release --locked
```

Both `where` commands should resolve to MSVC tools for the selected target, and the build should succeed. On ARM64, the native tools normally reside under
`VC\Tools\MSVC\<version>\bin\HostARM64\ARM64`; x64-targeting tools under `HostARM64\x64` do not supply the ARM64 linker. If a linker is still missing, verify the ARM64 component is installed,
repair the C++ installation if necessary, and inspect the initialization output. Missing headers or libraries may instead indicate an incomplete Windows SDK or environment.

`vcvarsall.bat` modifies only its current command process. For automation starting a fresh PowerShell process per command, invoke environment setup and Cargo in the **same** `cmd.exe` process;
do not assume that a previous invocation changed later processes. Replace the path and architecture as above:

```powershell
& $env:ComSpec /d /c 'call "<Visual Studio installation path>\VC\Auxiliary\Build\vcvarsall.bat" arm64 && where link && cargo test --locked'
if ($LASTEXITCODE -ne 0) { throw "MSVC setup or Cargo failed with exit code $LASTEXITCODE" }
```

Run the relevant checks below after setup. Native ARM64 tests require an ARM64 Windows machine; an x64 build running under emulation does not establish ARM64 behavior.

This setup guidance adapts QA-001 in the private best-practices collection's `docs/guides/validation-and-releases.md` at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` to this project's
Windows and MSVC targets. No reference assets were copied.

The contribution guidance in `CONTRIBUTING.md` adapts the collection's `CONTRIBUTING.md` and `.github/instructions/documentation.instructions.md` at the same commit to this project's
issue-first workflow and Windows validation. No reference assets were copied.

Release-channel selection follows CODE-001 and QA-001 from `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` at the same commit. `src/ui/release_check.rs` and its
`src/ui/tests/release_check.rs` fixtures use local SemVer comparisons and synthetic responses; no
reference assets were copied and the tests make no network requests.

## Directory ownership

| Path | Owns |
| --- | --- |
| `src/lib/` | Sensor readers, shared data and presentation logic used by both executables. |
| `src/ui/` | The Windows window application and its UI-only code. |
| `src/cli/` | The terminal executable and its output rendering. |
| `.github/scripts/` | Implementation scripts called by GitHub workflows, including the optional MSIX packager. |
| `start.ps1`, `start.sh`, `scripts/` | Contributor CLI entrypoints, shared dispatch and owned-process supervision; never release payloads. |
| `src/lib/tests/`, `src/ui/tests/`, `src/cli/tests/` | Unit-test modules attached to their corresponding Rust source modules. |
| `tests/` | Rust integration-test entrypoints, including `cli.rs` and `privacy.rs`. |
| `tests/automation/` | Node.js tests for repository automation, including `sync-main.test.cjs`. |
| `docs/` | Project documentation and contributor guidance. |

Release packaging renders `docs/privacy.md` as root-level `privacy.txt` using `.github/scripts/privacy-text.cjs`;
`tests/automation/privacy-text.test.cjs` covers the supported formatting and missing-input failures.
The ZIP and MSIX packages include this rendered local policy; the ZIP smoke check rejects a `docs`
folder or unexpected root entries.

`src/ui/view.rs` prepares dashboard rows and makes layout decisions without Win32 calls.
`src/ui/sampling.rs` owns worker polling, storage cadence and the latest-sample mailbox; its fixture
tests cover publication and a pause during a read. `src/ui/window.rs` retains native window state,
drawing, worker startup and shutdown, DXCore FFI and HWND notification. Message dispatch and Win32
state borrowing remain in the separate [#147 audit](https://github.com/simonkurtz-MSFT/hardware-info/issues/147).

Window creation, privilege-handoff discovery and tray recovery use the same exact title.
The native handoff fixture creates a hidden window with that title and checks discovery without
launching UAC or reading hardware. For a manual check, switch between Standard user and Administrator,
accepting the UAC prompt; also confirm a tray-hidden window can be restored by starting the app again.
The dashboard holds a session-local named version reservation across the hidden privilege replacement.
Native fixtures cover duplicate and distinct versions, a second process, reservation lifetime, tray-version matching and failed handoff recovery.
Live cross-integrity and UAC behavior requires an interactive Windows session; verify both privilege directions, cancellation, concurrent launches and tray recovery manually.
Versions built before this reservation existed cannot participate in its coordination.

This adapts CODE-001 and QA-001 from `docs/guides/style-and-coding.md` and `docs/guides/validation-and-releases.md` in the private best-practices collection at commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`: the local adaptation uses existing Win32 APIs and native isolated fixtures; no reference assets were copied.

Section copy and information actions use the installed Windows 11 Segoe Fluent Icons font
(`Copy` U+E8C8 and `Info` U+E946), scaled for the current DPI and colored for the active theme.
If the font or either glyph is unavailable, the previous local artwork remains available.
This follows ICON-001 in the private best-practices collection's `docs/guides/iconography.md`
at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`; no reference assets were copied.
The native font test checks supported scales and rejects substituted fonts without reading hardware.

Unavailable-value filtering follows CODE-001 and QA-001 from `docs/guides/style-and-coding.md` and `docs/guides/validation-and-releases.md` in the private best-practices collection at commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. The local adaptation keeps cached rows intact and filters only window presentation in `src/ui/view.rs` and `src/ui/window.rs`.
Deterministic tests in `src/ui/tests/view.rs`, `window.rs`, `menu.rs`, `settings_store.rs` and `handoff.rs` cover missing/mixed readings, empty cards, toggling, reset and restart preservation.
Registry tests use isolated keys; window tests draw synthetic data into a memory DC. No live hardware, UAC, network requests or reference assets are needed or copied for this behavior.
For battery fields, the window remembers only per-slot visibility flags, not past readings. Tests cover loss and recovery of readings and the default and rearranged layouts; this does not yet retain
removed batteries or other dashboard fields.

For hover-open and persistent Settings menus, CODE-001 and QA-001 from `docs/guides/style-and-coding.md` and `docs/guides/validation-and-releases.md` at the same commit map to
`src/ui/menu_window.rs`, `src/ui/window.rs` and their `src/ui/tests/` modules. Hidden-window tests exercise mouse and keyboard commands with fixture settings, without changing user settings or
launching a privilege handoff; the existing popup and owner boundaries are retained, and no reference assets were copied.

For dashboard section rearrangement and collapse, CODE-001 and QA-001 from the same reviewed guides
map to `src/ui/view.rs`, `src/ui/window.rs`, `src/ui/settings_store.rs` and their focused tests. Pure
layout normalization, movement and collapse state remain platform-independent; persistence uses the
existing per-user settings boundary and reads legacy layouts as expanded. Hidden-window and
isolated-registry tests use deterministic fixtures. No reference assets or code were copied.

The battery reader follows CODE-001 from `docs/guides/style-and-coding.md` in the private best-practices collection at commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`: `src/lib/battery.rs` confines Windows I/O, while `src/lib/tests/battery.rs` uses synthetic responses.
This adapts the guidance to the existing `windows-sys` boundary; no reference asset was copied.
Battery detail labels are prepared in `src/lib/report.rs` and aligned by `src/ui/window.rs`; `src/ui/tests/view.rs` covers available and missing values.
For regional number formatting, CODE-001's separation of pure logic and platform calls maps `docs/guides/style-and-coding.md` at the same commit to
`src/lib/number_format.rs` and `src/lib/win.rs`. The UI uses the existing interactive-profile scope in `src/ui/settings_store.rs`; deterministic tests use synthetic regional settings.

The fixed footer adopts THEME-001, CODE-001 and QA-001 from
`docs/guides/themes-and-appearance.md`, `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` in the private best-practices collection at commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Their local destinations are `src/ui/window.rs`,
`src/ui/status_bar.rs`, `src/ui/tests/window.rs` and `src/ui/tests/status_bar.rs`. The adaptation
uses the existing native light/dark palette and process meter, keeps release checks opt-in, and
tests derived footer state with synthetic data; no reference code or assets were copied.

For the content scrollbar, CODE-001 and QA-001 from the same reviewed guides map to
`src/ui/window.rs` and `src/ui/tests/window.rs`. A native child control reserves its gutter
independently of overflow; a hidden-window fixture checks its bounds and transitions without
reading hardware. No reference code or assets were copied. On Windows, also resize the window
and enable unavailable values to check the visible menu, footer and scrollbar as content changes.

For the interactive move/resize polling pause, CODE-001 and QA-001 from the same reviewed guides
map to `src/ui/window.rs` and `src/ui/tests/window.rs`. The adaptation retains the existing worker
and snapshot cache, combines minimize and move/size pause reasons, and wakes the worker only on
resume. Hidden-window tests inject readings and storage results without sensor access or settings
writes. They cover frozen readings during resize paints, late results, overlapping pauses, first
sample loading and resume without extra polls. No reference code or assets were copied.
On Windows, also drag each border and a corner for longer than the configured refresh interval,
pause with the mouse held, then release or press Escape. Values must stay fixed during the drag,
layout must remain responsive, and polling must resume afterward. Native cancellation and
physical-device timing need this interactive check; synthetic notifications do not prove them.

Rust unit-test files are included by their parent source module with `#[cfg(test)]` and `#[path = "tests/<module>.rs"]`. This keeps tests out of production builds while preserving access to private
implementation. They are not standalone Cargo integration-test targets. Rust integration tests remain under the Cargo-discovered `tests/` directory. The privacy source checks scan production Rust
files and intentionally skip the `tests/` subdirectories under `src/`.

Test-only fixtures and support code belong in explicit test-owned locations: keep private Rust unit-test support beside its test module in `src/*/tests/`, Rust integration fixtures under
`tests/fixtures/`, and automation fixtures or helpers under `tests/automation/`. Helpers should be imported by their owning tests, not named as test entrypoints or left for runner discovery.

The `microsoft-store` Cargo feature selects a standard-user-only window build. Its settings, menu and startup behavior are covered by running the Rust tests with that feature; its elevation adapter
rejects process handoffs without importing the normal build's privilege-launch implementation. The release packager builds this feature only for a new highest stable SemVer release when all Partner
Center identity variables are configured.

## Naming

- Rust source and module filenames, module names, and test functions use `snake_case`; test names describe the behavior or component under test.
- In applicable Rust test files, group and label positive success-path cases and negative failure, invalid-input and boundary cases. Assert observable results and preservation of unrelated behavior.
  Do not invent a category where the behavior has no meaningful opposite path.
- JavaScript test entrypoints use `<behavior>.test.cjs`. Keep the `.cjs` extension consistent with the CommonJS automation implementation they test.
- Fixture and helper filenames identify their test owner and do not use the `.test.cjs` entrypoint suffix.

## Documentation review

Document behavior that a reader would otherwise have to reconstruct from implementation. Public Rust APIs should describe contracts and important outcomes; private helpers need documentation or
comments only for non-obvious roles or assumptions. Unsafe operations and FFI boundaries must state the requirements that make each operation valid and keep `// SAFETY:` comments adjacent to the
operation.

Tests should explain the contract or regression they protect, especially privacy allowlists, platform boundaries, fixtures, denied permissions and unavailable sensors. Scripts and automation should
state purpose, inputs, outputs and failure behavior. Procedures and detailed limitations belong in `docs/`, not in oversized comments.

Change documentation in the same commit as code and remove stale comments. Do not add line-by-line narration or a comment merely because a rule says files need comments. Documentation completeness is
reviewed through code review and the objective Rustdoc/link and Markdown lint gates; coverage percentages remain informational and do not define documentation quality.

## Local and CI commands

CI runs on pull requests and is reused by the release workflow, not on pushes to `main`. Its Windows x64 job runs formatting, Rust lint and Rust tests for both the ordinary and Store builds, then
collects informational coverage in the same runner after the required checks pass. Its Node.js job runs Markdown lint and automation tests.
Its ARM64 job cross-lints all targets but cannot run them without a
hosted ARM64 Windows runner. Tests may compile
test executables; GitHub builds distributable release executables only in the tag-triggered release packaging job. Markdown lint limits prose and headings to 200 characters per line; tables,
fenced code blocks and lines containing links are exempt.

CI invokes the shared Developer CLI for host validation and ARM64 cross-lint.
`validate` includes both ordinary and Store Windows feature gates. Existing Node automation tests and Markdown lint remain separate, as do
informational coverage and ARM64 cross-lint. Release metadata and archive inspection remain in the release packager.
The low-level equivalents below remain useful when diagnosing a particular tool.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"
cargo doc --locked --no-deps
Remove-Item Env:\RUSTDOCFLAGS
cargo test --locked
node .github/scripts/rust-coverage.cjs
npx --yes markdownlint-cli2@0.24.2 --no-modules
node --test tests/automation
cargo clippy --locked --all-targets --target aarch64-pc-windows-msvc -- -D warnings
cargo build --release --locked
cargo build --release --locked --target aarch64-pc-windows-msvc
cargo test --locked --features microsoft-store
```

The release build commands above are local validation; GitHub runs them only as part of release packaging.
Building the MSIX packages additionally requires the Windows SDK `MakeAppx.exe` and the four Partner Center identity variables documented in [releases.md](releases.md).

### Rust lint and formatting policy

`Cargo.toml` is the shared lint policy for the library, binaries, build script and tests. The pinned toolchain supplies rustfmt, rustc and Clippy. Rustfmt checks formatting separately; Clippy retains
its default lint groups and compiler lints, and CI promotes warnings to errors. The manifest denies unsafe operations inside unsafe functions unless explicitly scoped, ignored must-use results and
unsafe blocks without adjacent safety explanations. It also denies `dbg!` (which can disclose values and locations), unfinished `todo!` and `unimplemented!` paths, and float literals whose precision
would be silently lost. Fix findings rather than disabling rules; any exception must be as narrow as possible and explain why it is necessary.

The audit evaluated individual restriction lints rather than enabling a whole group. `print_stdout` is unsuitable because terminal output is the CLI's purpose. `mem_forget` is unsuitable for a
stuck Surface hub request: the driver may still own the transfer buffer and event, so the existing failure path deliberately retains them until process exit.

`cargo fmt --all` checks Cargo's source tree, including test modules; it does not lint macro expansions. On x64, `--all-targets` checks the library, both binaries, the host build script, unit tests
and integration tests, including Windows and x64 conditional code. ARM64 cross-lint checks the same target categories with ARM64 conditional code, but the build script itself runs on the x64 host.
There are currently no examples or benches. Neither supported CI target checks non-Windows alternatives, the unsupported-architecture fallback, or ARM64-only host build-script branches. Conditional
code is checked only when selected, and linting cannot establish runtime behavior; native ARM64 tests and validation of physical devices remain separate release checks.

Both executable icons are generated at build time from `src/ui/icon.rs` by `src/ui/icon_file.rs`, using the same artwork as the running window. The executable includes 16, 32, 48, 64, 256
and 512-pixel representations. The release packaging script renames Cargo's `hardware-info.exe` to `Hardware Info.exe` and `hardware-info-cli.exe` to `Hardware Info CLI.exe`; this does not
change the Cargo targets. The icon encoding has fixed inputs and therefore no invalid-input test category. The private
best-practices `docs/guides/iconography.md` at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` informed this reuse of the existing maintained artwork; no reference asset was copied.

Coverage prerequisites on Windows x64 are Rust 1.91.0 from `rust-toolchain.toml`, the separately pinned `nightly-2026-12-20` compiler with `llvm-tools-preview`, and `cargo-llvm-cov` 0.9.4. Install the
coverage-only tools with:

```powershell
rustup toolchain install nightly-2026-12-20 --profile minimal --component llvm-tools-preview --target x86_64-pc-windows-msvc
cargo install cargo-llvm-cov --version 0.9.4 --locked
```

`node .github/scripts/rust-coverage.cjs` runs every Rust test target under LLVM coverage, rejects an empty test run or incomplete/malformed report and verifies the production-source inventory. The
fresh machine-readable LLVM JSON report is written to `target/llvm-cov/rust-coverage.json`; CI retains it as the `rust-coverage-report` artifact when available and shows totals in the job summary.
Coverage has no enforced minimum. Missing tools, reports or artifacts produce a warning, not a failed job. The separate `cargo test --locked` step remains required; format and lint checks also remain
blocking. The reporting script itself exits with an error for incomplete or invalid data rather than presenting misleading totals. No application dependency or runtime network access is added by this
tooling.

Positive and negative scenarios should use deterministic fixtures and isolate Windows boundaries behind safe test seams. Cover invalid data, missing readings, unavailable sensors, denied permissions,
OS/FFI failures, partial setup, cancellation and recovery where those paths exist. Tests should assert user- observable outcomes and that an unrelated successful operation remains usable. Do not read
real hardware or make network requests in test code.

Adapter inventory tests use deterministic device-property fixtures and pure classification and availability
logic. They do not enumerate live devices or call network APIs; `tests/privacy.rs` pins the SetupAPI call and
property boundary.

Some suites intentionally have only one category: `tests/privacy.rs` is a negative-only policy guard; `src/ui/tests/icon.rs` and `glyph.rs` verify deterministic raster output with no invalid-input
API; and `src/ui/tests/elevation.rs` covers safe native helper behavior while live UAC denial requires an elevated interactive desktop. The handoff coordinator's permission, OS-error, cancellation and
recovery outcomes are tested with deterministic fakes in `src/ui/tests/handoff.rs`. These are documented limits, not reasons to add contrived tests.

### Rust coverage scope and rollout

The eligible production universe is every `.rs` file recursively under `src/lib/`, `src/ui/` and `src/cli/`, except their `tests/` subdirectories. The reporter discovers that set from disk and
requires a report entry for every file with executable code, including files with zero covered lines. The 41-file source universe currently includes 40 instrumented files; `src/lib/lib.rs` contains
only module declarations and a compile-time version constant, so LLVM has no executable records for it. The reporter marks that file as not instrumentable and fails if it later contains a function
without a report entry. Rust unit-test modules under `src/*/tests/` and integration tests under `tests/` execute in the coverage run but are not part of production percentages. `build.rs` is excluded
because it is build configuration, not shared-library, CLI or window production code. No generated or vendored Rust source is in the eligible set. Windows x64 coverage includes the platform-gated
source compiled for that target; zero-coverage Win32 FFI files remain visible and are not excluded. Coverage is not native ARM64 runtime validation.

The historical whole-project Windows x64 baseline on 2026-12-20 with `cargo-llvm-cov` 0.9.4 and
`nightly-2026-12-20` was 5,280/6,122 lines (86.25%), 585/659 functions (88.77%), and 771/1,104
branches (69.84%). The previous baseline before native UI tests was 49.84% lines and 36.56%
branches. Hosted coverage differs because the runner does not have the same hardware.

Issue #81's local Windows x64 shared-library baseline, measured before its test changes on
2026-12-21 with the same tool versions, was 2,114/2,343 lines (90.23%), 298/314 functions
(94.90%), and 398/496 branches (80.24%). The initial changes reached 2,174/2,359 lines (92.16%),
304/316 functions (96.20%), and 415/496 branches (83.67%). After adding deterministic mocks for
hardware-facing boundaries, coverage is 2,260/2,431 lines (92.97%), 315/327 functions (96.33%),
and 417/498 branches (83.73%). The line milestone is met; branch coverage remains 6.27 percentage
points below the 90% goal. The report includes all 40 production files and does not exclude
zero-coverage files. Tests mock battery enumeration results, device opens and IOCTL responses,
storage opens and query results, and Surface hub overlapped I/O, including failures, timeouts,
cancellation and malformed responses. They do not enumerate physical devices or communicate with
sensor hardware; the native Windows API adapters and live device behavior remain unexercised.
Line, function, and branch coverage are informational, with no minimum required for a successful
build. Branch coverage uses LLVM's unstable option on the pinned nightly compiler.

The least-covered library files at baseline were `storage.rs` at 141/222 lines (63.51%) and
30/58 branches (51.72%), and `surface_fan.rs` at 104/165 lines (63.03%) and 19/28 branches
(67.86%). After the initial changes, storage reached 198/238 lines (83.19%) and 43/58 branches
(74.14%); Surface fan reached 106/165 lines (64.24%) and 19/28 branches (67.86%). With mocked
hardware-facing boundaries, storage is 212/246 lines (86.18%) and 43/58 branches (74.14%);
Surface fan is 144/193 lines (74.61%) and 20/28 branches (71.43%).

For issue #105, an x64 coverage run on 2026-12-22 used the same pinned tools under x64 emulation
on an ARM64 Windows machine:

| Shared-library metric | Baseline | First pass | Final |
| --- | ---: | ---: | ---: |
| Lines | 2,258/2,431 (92.88%) | 2,284/2,440 (93.61%) | 2,383/2,462 (96.79%) |
| Functions | 313/327 (95.72%) | 316/330 (95.76%) | 338/344 (98.26%) |
| Branches | 419/498 (84.14%) | 427/498 (85.74%) | 457/500 (91.40%) |

The denominators changed as code was separated from Windows calls for deterministic tests and
topology gained a guard against oversized responses. LLVM counts generic instantiations, so the
function totals are not a count of distinct source functions. No production source was excluded.

The x64 MSVC environment was initialized with `vcvarsall.bat arm64_x64`. Because the Rust host was
ARM64, the equivalent coverage invocation selected the x64 toolchain explicitly:

```powershell
cargo +nightly-2026-12-20-x86_64-pc-windows-msvc llvm-cov --locked --all-targets --branch --summary-only --json --output-path target\llvm-cov\rust-coverage.json
```

The resulting report was checked with the existing `productionSources`, `readCoverageReport`,
`checkCoverage`, `parseTestCount` and `formatSummary` functions from `.github/scripts/rust-coverage.cjs`.
The final run discovered 456 tests and included all 41 eligible production files. The regular
`node .github/scripts/rust-coverage.cjs` command remains the documented entry point on an x64 host.
Totals may vary with the host and available Windows services; they are informational, not a gate.

The fixtures cover incomplete device inventories, stale battery tags, malformed SetupAPI and
topology responses, PDH setup and polling failures, ACPI-to-Surface fallback, and unavailable
report rows. Battery, disk, and Surface native query adapters also exercise failure on Windows'
`NUL` device. Surface wait coverage uses a private unnamed event. These tests do not open
physical sensors or disks. Coverage for `storage.rs` reached 235/246 lines, 29/30 functions and
51/58 branches; `surface_fan.rs` reached 175/193 lines, 20/22 functions and 22/28 branches.

The remaining gaps include hardware-dependent native enumeration and successful device I/O,
Windows service failures that cannot reliably be induced, and architecture-specific code outside
the x64 build. Surface cancellation decisions are covered by simulated pending operations, but
the tests do not force an actual stuck driver or intentionally retain a native transfer. Some
defensive branches, such as exhausting the entire battery enumeration index, cannot reasonably
be reached. Use controlled integration environments for the native gaps rather than loosening
safety or privacy checks.

The first milestone is at least 90% for both lines and branches in the shared Rust library (`src/lib/`). CI prints library line, function and branch totals separately from the same validated report.
These totals exclude the UI, CLI and test files. The library milestone is an aspirational goal, not a gate. Prefer synthetic firmware and device responses for library tests so coverage does not depend
on the runner's hardware.

On 2027-01-02, the documented x64 coverage invocation on an ARM64 host measured the shared library
before and after additional deterministic classification and boundary tests. Lines increased from
2,841/3,041 (93.42%) to 2,869/3,041 (94.34%); branches increased from 495/562 (88.08%) to
504/562 (89.68%). These tests cover optical aliases and missing names, network classification,
invalid locale separators, storage bus descriptors and inventory limits, and power-source changes.
The standard ARM64 coverage invocation could not merge its profiling data on this host; the numbers
above are from the x64 fallback, not native ARM64 coverage. Hardware-dependent native paths remain
subject to the limitations above.

The default suite exercises native window and menu procedures in hidden windows, rendering with synthetic readings, startup placement, worker pause and resume, isolated settings, and the meter for the
test process. It also tests startup privilege decisions and profile-read failures, the native startup watchdog and sampler attachment, and privilege launch arguments and polling against the test
process and a hidden window. Failed handoff tests exercise privilege restoration and report simulated write failures without displaying dialogs. Native popups exercise menu switching and keyboard
routing without showing or activating a window. Window placement tests intercept writes and verify errors without touching saved settings. Tray icon ownership, clock and thermal query errors, and
Surface hub selection, reads and cancellation use fixtures that need neither Explorer nor sensor hardware. The tests also exercise storage request layouts, mocked storage open/query operations,
malformed NVMe responses, battery enumeration decisions, mocked battery open/query operations, and mocked Surface hub event, overlapped submission, wait, cancellation and result handling through
deterministic seams. The native Windows adapters and physical-device behavior are not exercised.
Remaining uncovered branches include live Windows I/O paths as well as many in
`src/ui/window.rs`. Prioritize fixture-driven Win32 failure paths there, then test Explorer tray
integration, elevated handoff, and device failures in controlled Windows environments. Raise each
floor after measuring it over the full source inventory. Coverage is not proof of correctness.

The automation tests require Node.js 24 or later; CI uses Node.js 26 for both Node checks. They use mock API responses and local fixtures, without updating branches or publishing releases.
`cargo test --locked` discovers the Rust unit tests through their `#[cfg(test)]` module declarations and the Rust integration tests under `tests/`; it does not discover or execute the Node suite. CI
invokes the Node suite separately, so neither suite is silently omitted or run twice.

For an optional local comparison of dashboard drawing with synthetic data, run `cargo test --release --locked --bin hardware-info measure_synthetic_dashboard_repaints -- --ignored --nocapture`. This
deliberately ignored timing test performs no sensor reads and measures layout and drawing calls on a memory DC, not complete window paints or startup. Compare repeated runs on the same machine; it is
not a CI performance gate.

### Synthetic storage refresh baseline

Run the following on Windows in an initialized native MSVC environment. It uses synthetic storage
data and queries only the test process's CPU time and private working set; it does not read sensors.

```powershell
cargo test --release --locked --bin hardware-info measure_synthetic_storage_refresh -- --ignored --nocapture --test-threads=1
```

The test warms each operation, then measures snapshot cloning, storage row formatting, live plus
storage row formatting, and constructing initial dashboard rows followed by storage rows. It uses
one, four and sixteen fully populated synthetic NVMe devices, a minimal synthetic system and an empty
live snapshot. It reports elapsed time, process CPU time and private working set before and after each
loop. It runs the operations sequentially in one process, not at the application's sampling cadence.

On 2026-12-23, three release-profile runs on native Windows ARM64 with Rust 1.91.0 yielded these
ranges, in microseconds per operation:

| Synthetic drives | Clone wall / CPU          | Storage rows wall / CPU       | Live and storage rows wall / CPU | Initial rows wall / CPU       |
| ---------------- | ------------------------- | ----------------------------- | -------------------------------- | ----------------------------- |
| 1                | 0.076–0.085 / 0.047–0.078 | 1.878–2.354 / 1.562–2.188     | 2.400–2.632 / 1.562–2.500        | 3.203–4.233 / 1.562–3.125     |
| 4                | 0.246–0.494 / 0.234–0.281 | 7.134–11.490 / 7.188–8.125    | 7.778–15.086 / 7.188–8.750       | 8.900–10.629 / 7.812–10.938   |
| 16               | 0.971–1.305 / 0.828–1.047 | 31.325–42.722 / 25.938–34.375 | 30.079–51.409 / 27.188–41.875    | 30.203–44.374 / 28.125–40.625 |

During the 50,000-iteration sixteen-drive storage-row loop, private working set increased by
270,336–303,104 bytes between the before and after readings. This is neither allocation count nor
allocated bytes: the allocator and operating system can retain or reclaim pages, and earlier phases
affect later ones. CPU counters have coarse resolution, especially for short loops; scheduling,
optimization, fixture size and machine load also affect the results. The initial-row loop is a
construction proxy, not a measurement of process startup, Windows initialization, hardware reads
or first paint. No physical hardware, idle CPU, actual application working set, peak memory or
allocation counts were measured.

This baseline does not justify added caching complexity on its own. No ownership or invalidation
change was made, so cadence, pause handling, and invalidation on storage or unit changes are
unchanged. Compare repeated measurements on the target machine before proposing an optimization;
measure its startup and refresh behavior separately.

## Shared guidance reviewed

The [best-practices collection](https://github.com/simonkurtz-MSFT/best-practices) was reviewed at full commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Its
[`docs/guides/repository-structure.md`](https://github.com/simonkurtz-MSFT/best-practices/blob/dd47d8962eeb21d6b3e151dcebfafcad4b5712cc/docs/guides/repository-structure.md) informs the
responsibility-based layout documented here. Its
[`templates/instructions/javascript.instructions.md`](https://github.com/simonkurtz-MSFT/best-practices/blob/dd47d8962eeb21d6b3e151dcebfafcad4b5712cc/templates/instructions/javascript.instructions.md)
informs the automation test naming and discovery guidance.

The collection's `docs/guides/style-and-coding.md` and `docs/guides/copilot-customization.md` at that same commit also inform the engineering priorities in `.github/copilot-instructions.md`. The local
adaptation emphasizes privacy-safe measurement and the application's Windows and security boundaries; no reference text or assets were copied.

For the storage refresh baseline, `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` at collection commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` inform `src/ui/tests/view.rs` and this guide. The local
adaptation measures synthetic fixtures and current-process counters without copying reference assets.

The collection's `docs/guides/style-and-coding.md` and `docs/guides/validation-and-releases.md` also inform the handoff's pure diagnostics and boundary tests in `src/ui/handoff.rs`,
`src/ui/tests/handoff.rs` and `src/ui/tests/settings_store.rs`. The tests use Rust's existing runner, deterministic platform fakes and an isolated registry key; live UAC and cross-integrity behavior
require separate Windows validation.

The collection's
[`templates/automation/testing/check-coverage.mjs`](https://github.com/simonkurtz-MSFT/best-practices/blob/dd47d8962eeb21d6b3e151dcebfafcad4b5712cc/templates/automation/testing/check-coverage.mjs)
also informs fail-closed report validation and exact threshold checks. No template code was copied: its JavaScript/Istanbul input was adapted to LLVM's Rust coverage JSON in
`.github/scripts/rust-coverage.cjs`, with focused gate tests in `tests/automation/rust-coverage.test.cjs` and the complete Rust source inventory above.

This repository adapts those practices to Cargo's privacy model: unit tests remain private child modules under `#[cfg(test)]` rather than becoming integration-test APIs. The source-to-destination
changes are the Rust unit-test modules in `src/lib/*.rs`, `src/ui/*.rs`, and `src/cli/*.rs` to the corresponding `src/*/tests/*.rs` files, and `.github/scripts/sync-main.test.cjs` to
`tests/automation/sync-main.test.cjs`. No reference assets or code were copied.

For saved window placement, CODE-001's separation of pure decisions from platform calls maps to `docs/guides/style-and-coding.md` at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`, implemented in
`src/ui/placement.rs` and `src/ui/tests/placement.rs`, with registry access kept in `src/ui/settings_store.rs`. The local adaptation uses deterministic geometry tests and existing Windows APIs; no
shared code or assets were copied.

Storage reporting adapts CODE-001 and QA-001 from `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` at collection commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` to
`src/lib/fan.rs`, `src/lib/storage.rs`, `src/lib/tests/storage.rs`, `src/ui/view.rs` and
`src/ui/tests/view.rs`. User-facing behavior is documented in `README.md`, `docs/user-guide.md` and
`docs/sensors.md`. The local boundary uses the existing SetupAPI enumeration, one descriptive device
property and fixed read-only storage queries, with synthetic response buffers and conservative bus
classification; no reference code or assets were copied.

For menu interaction, the same collection commit's `docs/guides/style-and-coding.md` and `docs/guides/themes-and-appearance.md` inform `src/ui/menu.rs`, `src/ui/menu_window.rs`, `src/ui/window.rs` and
their tests. The browser-specific appearance guidance is adapted to the existing Win32 palette and drawing code; no reference assets or code were copied.

For display reporting, CODE-001's separation of pure decisions from platform calls maps to
`docs/guides/style-and-coding.md` at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`, implemented in
`src/ui/display.rs` and the confined Windows boundary in `src/ui/window.rs`, with deterministic tests in
`src/ui/tests/display.rs`. The local adaptation uses only allowlisted display configuration fields and
keeps all display data in memory; no reference code or assets were copied. The tests use synthetic
paths and do not verify live enumeration or monitor hot-plug on physical displays. The ARM64 build is
cross-compiled and is not executed by the available test environment.

For GitHub Actions, `docs/guides/github-workflows.md` and `.github/instructions/automation.instructions.md` from collection commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` inform the action pinning
guidance in `.github/copilot-instructions.md` and the updates in `.github/workflows/ci.yml` and `.github/workflows/release.yml`. The local adaptation requires checking latest stable releases,
verifying full commit hashes and release tags, and checking runtime compatibility; no reference workflow or code was copied.

The Rust lint policy adapts `docs/guides/style-and-coding.md` and `docs/guides/validation-and-releases.md` at the same commit to `Cargo.toml`, `.github/workflows/ci.yml` and this guide. It uses
Cargo's existing lint configuration and separates formatting, lint and tests; no reference asset was copied.

For refactoring reviews, `docs/guides/style-and-coding.md` at collection commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc` informs `.github/agents/refactoring-evaluator.agent.md` and
`.github/copilot-instructions.md`. The local adaptation emphasizes the project's privacy boundaries, measured performance and full-scope lint checks; no reference asset was copied.
