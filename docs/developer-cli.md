# Hardware Info Developer CLI

The Developer CLI is source-checkout tooling for contributors, not the distributed
`hardware-info-cli` sensor application. PowerShell and Bash entrypoints call the same
standalone Rust program. It has no crates and is not an application Cargo target.

Use it to inspect prerequisites, prepare Rust explicitly, check the latest package
release, and run Cargo builds and checks. It does not publish or create packages.
Windows ZIP and MSIX packaging stages explicitly selected application files, not
the Developer CLI.

## Get started

Start with PowerShell 7.3+ (Windows) or Bash (Linux).
Builds need a native compiler and linker. Windows uses MSVC and a Windows SDK;
Linux also needs `setsid` from util-linux. If these are missing, install the
[build tools](#build-tools) first. Then install [rustup](https://www.rust-lang.org/tools/install)
and reopen the terminal before running `setup`.
Node.js is **not** required for the Developer CLI. Existing separate Node-based
repository automation and Markdown lint still need Node.js.

```powershell
.\start.ps1 setup
.\start.ps1 run
```

```bash
bash start.sh setup
bash start.sh validate
```

On Windows, `run` builds and opens the window. Linux `validate` checks the portable
library without launching the Windows app.

`setup` installs the pinned native Rust toolchain and components, compiles the helper
under `target/developer-cli`, and fetches the locked dependencies. No separate
`restore` step is needed. Rerun `setup` if the helper is missing or its source changes.
`check` is read-only once setup is complete.
Before setup, plain `check` reports whether rustup, rustc and Cargo are on PATH,
then exits nonzero with setup guidance; full target and component inspection needs
the compiled helper.
Both entrypoints locate the repository relative to themselves, including paths with
spaces and invocations from outside the checkout.

## Build tools

Run `.\start.ps1 install-build-tools` on Windows or `bash start.sh install-build-tools` on Linux.
You can also select **Setup** > **Install native build tools**. This command works before Rust
setup and may ask for administrator approval. Skip it if your current build tools already
work. Reopen the terminal after installation and run `setup`.

On a fresh Windows machine, WinGet from **App Installer** installs Visual Studio Build Tools
with the C++ workload, x64 and ARM64 MSVC, and a Windows 11 SDK. If Visual Studio is already
installed but missing components from the recipe, use **More** > **Import configuration** in
Visual Studio Installer, choose [`scripts/build-tools.vsconfig`](../scripts/build-tools.vsconfig),
and apply the changes. This also works without WinGet. See
[development prerequisites](development.md#development-prerequisites) for manual component selection
and architecture-specific linker troubleshooting.

On Linux, APT installs `build-essential` and `util-linux` after refreshing package lists. DNF
installs `gcc`, `glibc-devel`, `binutils` and `util-linux`. The package manager may prompt
before installation. On other distributions, install the equivalents with your package manager.

## Interactive menu

Run `.\start.ps1` or `bash start.sh` with no arguments in a terminal to open **Run locally**,
**Verify**, and **Setup**. Press the displayed key to select immediately; `b` goes back,
`h` shows help and `q` quits. Menu actions invoke the same scriptable commands with
their native defaults. Failed actions report their exit code and return to the menu.
Linux does not show Windows launch actions.

The menu can open before Rust setup and does not run anything until you select an action.
Use **Setup** > **Set up Rust and restore dependencies** to prepare a fresh checkout.
Redirected input or output prints plain help instead of prompting. Explicit `help`
always works offline without Rust, file changes or authentication.

## Commands

| Command | Behavior |
| --- | --- |
| `help`, `--help`, `-h` | Offline usage and examples. Also shown when no command is supplied outside a terminal. |
| `install-build-tools` | Explicitly install native build prerequisites via WinGet, APT or DNF. No Rust setup required. |
| `setup` | Install the pinned toolchain with rustfmt and Clippy, compile the CLI, and fetch locked dependencies. Defaults to the native target. |
| `check` | Inspect the host, selected target, Cargo and required Rust components; does not install them. |
| `restore` | Fetch locked Cargo dependencies. |
| `packages` | Print locked crates.io versions and query the registry for current releases; does not update manifests or lockfiles. |
| `format-check`, `format` | Check Rust formatting, or explicitly rewrite it. |
| `lint` | Run locked Clippy with warnings denied. |
| `test` | Run locked native Rust tests; Linux runs portable library tests only. |
| `build`, `release` | Build Windows binaries or the Linux portable library; never package. |
| `doc` | Build Rust documentation with warnings denied. |
| `validate` | Run formatting, Rustdoc, ordinary tests and Clippy; on Windows also run Store-feature lint and tests. |
| `run`, `run-cli` | Build and launch the Windows GUI or console application. |

`--target native|x64|arm64` applies to `setup`, `check`, `restore`, `lint`, `test`,
`build`, `release`, `doc`, `run` and `run-cli`. Linux accepts only `native`.
Windows targets are `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`. The
default `native` is the Rust host. Explicit targets prevent inherited Cargo settings
from silently changing the selected architecture. Outputs use Cargo's target directory,
including the selected target triple.

For a Windows cross-build, run `setup --target x64` or `setup --target arm64` to add
the requested standard library and fetch its dependencies. The helper itself still
runs on the native host.

Cross-builds and cross-lints do not run the foreign target. `test`, `run` and `run-cli`
reject a target different from the Rust host. Run ARM64 tests on native ARM64 Windows
before release; install the matching host and target MSVC and SDK tools for cross-builds.
Linux builds and tests the portable library, not the Windows UI or executable.

Only `run` and `run-cli` accept arguments after `--`. They are forwarded as individual
arguments, not evaluated as shell text. For example:

```powershell
.\start.ps1 run-cli '--' --help
.\start.ps1 release --target arm64 --offline
```

## Side effects

PowerShell requires the quoted `'--'` separator; Bash accepts unquoted `--`.

`install-build-tools` is the only command that installs OS build packages.
`setup` explicitly installs Rust components, compiles the helper and restores dependencies.
`packages` checks locked crate versions against crates.io. Normal Cargo commands use
`--locked` and disable rustup automatic installation. Pass `--offline` to `check`,
`restore`, `lint`, `test`, `build`, `release`, `doc`, `validate`, `run` or `run-cli`
to use cached packages only; if a package is missing, the command fails without restoring it.
Formatting and compilation may write source or build outputs as their commands indicate.

## CI, tests and cancellation

Windows CI uses `validate` for the required Rust gates and uses `lint --target arm64`
for cross-lint. The separate Linux CI job retains the existing Node.js Markdown and
automation checks. Release metadata, archive inspection and optional informational
coverage remain in their existing scripts; `validate` does not run them. Run the
standalone Rust tests on each host with:

```powershell
rustup run 1.91.0 rustc --edition 2024 --test -D warnings scripts\dev.rs -o target\developer-cli\dev-tests.exe
.\target\developer-cli\dev-tests.exe
```

The tests inject process fixtures and do not install tools, read hardware or access
the network. They cover command selection, target checks, safe argument forwarding,
missing tools and failure propagation. Windows `tests/developer-cli/launch.ps1` and
Linux `tests/developer-cli/launch.sh` exercise noninteractive help and launcher failures.
The Windows test uses disposable fixtures under `target/developer-cli` and reports success only after all assertions and cleanup complete, even when a fixture deliberately returns a nonzero exit code.
They simulate package managers so tests cannot install OS build tools. The Linux fixture
also drives the menu through a pseudo-terminal. Both launch tests check owned-process
cleanup with harmless synthetic children.

Windows uses a separate PowerShell supervisor and a kill-on-close Job Object to stop
ordinary owned descendants on cancellation, including children without a console.
Linux uses a dedicated process group and signals it on cancellation. Applications
restarted through the UAC shell or processes intentionally escaping the group are not
CLI-owned and must be closed separately. Cancellation cannot undo already written
builds, caches or formatting. No cleanup targets pre-existing processes by name.

This adapts CLI-001 and QA-001 from `docs/guides/developer-cli.md` and
`docs/guides/validation-and-releases.md` in the private
[best-practices collection](https://github.com/simonkurtz-MSFT/best-practices) at
commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Local destinations are the
entrypoints, `scripts/dev.rs`, `scripts/dev-process.ps1`, `tests/developer-cli/`
and this guide. The adaptation uses a dependency-free standalone Rust dispatcher and
explicit setup, with no deployment commands.

The terminal presentation follows MockAPI's grouped shortcuts and APIM Samples' labelled
actions. The reviewed `start.ps1` and `start.sh` files are at
[MockAPI `6f28e040587a2d98bef901803f13ef1b8ed8f0d7`](https://github.com/simonkurtz-MSFT/MockAPI/tree/6f28e040587a2d98bef901803f13ef1b8ed8f0d7)
and [APIM Samples `e731b09541c299ca7dc934ba29c70feb2056ca3c`](https://github.com/Azure-Samples/Apim-Samples/tree/e731b09541c299ca7dc934ba29c70feb2056ca3c).
The local entrypoints share `scripts/dev-menu.txt` and show only Hardware Info commands.
The menu opens before setup and does not add a runtime dependency. No reference assets were copied.
