# Development layout and tests

## Directory ownership

| Path | Owns |
| --- | --- |
| `src/lib/` | Sensor readers, shared data and presentation logic used by both executables. |
| `src/ui/` | The Windows window application and its UI-only code. |
| `src/cli/` | The terminal executable and its output rendering. |
| `.github/scripts/` | Implementation scripts called by GitHub workflows. |
| `src/lib/tests/`, `src/ui/tests/`, `src/cli/tests/` | Unit-test modules attached to their corresponding Rust source modules. |
| `tests/` | Rust integration-test entrypoints, including `cli.rs` and `privacy.rs`. |
| `tests/automation/` | Node.js tests for repository automation, including `sync-main.test.cjs`. |
| `docs/` | Project documentation and contributor guidance. |

Rust unit-test files are included by their parent source module with
`#[cfg(test)]` and `#[path = "tests/<module>.rs"]`. This keeps tests out of
production builds while preserving access to private implementation. They are
not standalone Cargo integration-test targets. Rust integration tests remain
under the Cargo-discovered `tests/` directory. The privacy source checks scan
production Rust files and intentionally skip the `tests/` subdirectories under
`src/`.

Test-only fixtures and support code belong in explicit test-owned locations:
keep private Rust unit-test support beside its test module in `src/*/tests/`,
Rust integration fixtures under `tests/fixtures/`, and automation fixtures or
helpers under `tests/automation/`. Helpers should be imported by their owning
tests, not named as test entrypoints or left for runner discovery.

## Naming

- Rust source and module filenames, module names, and test functions use
  `snake_case`; test names describe the behavior or component under test.
- JavaScript test entrypoints use `<behavior>.test.cjs`. Keep the `.cjs`
  extension consistent with the CommonJS automation implementation they test.
- Fixture and helper filenames identify their test owner and do not use the
  `.test.cjs` entrypoint suffix.

## Local and CI commands

CI runs on pull requests and is reused by the release workflow, not on pushes
to `main`. Its Windows x64 job runs formatting, Rust lint and Rust tests; its
Node.js job runs Markdown lint and automation tests. Its ARM64 job cross-lints
but does not run tests because a hosted ARM64 Windows runner is unavailable.
Tests may compile test executables; GitHub builds distributable release
executables only in the tag-triggered release packaging job.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
npx --yes markdownlint-cli2@0.24.2 --no-modules
node --test tests/automation
cargo clippy --locked --lib --bins --target aarch64-pc-windows-msvc -- -D warnings
cargo build --release --locked
cargo build --release --locked --target aarch64-pc-windows-msvc
```

The release build commands above are local validation; GitHub runs them only
as part of release packaging.

The automation tests require Node.js 24 or later; CI uses Node.js 26 for both
Node checks. They use mock API responses and local fixtures, without updating
branches or publishing releases.
`cargo test --locked` discovers the Rust unit tests
through their `#[cfg(test)]` module declarations and the Rust integration tests
under `tests/`; it does not discover or execute the Node suite. CI invokes the
Node suite separately, so neither suite is silently omitted or run twice.

## Shared guidance reviewed

The [best-practices collection](https://github.com/simonkurtz-MSFT/best-practices)
was reviewed at full commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Its
[`docs/guides/repository-structure.md`](https://github.com/simonkurtz-MSFT/best-practices/blob/dd47d8962eeb21d6b3e151dcebfafcad4b5712cc/docs/guides/repository-structure.md)
informs the responsibility-based layout documented here. Its
[`templates/instructions/javascript.instructions.md`](https://github.com/simonkurtz-MSFT/best-practices/blob/dd47d8962eeb21d6b3e151dcebfafcad4b5712cc/templates/instructions/javascript.instructions.md)
informs the automation test naming and discovery guidance.

The collection's `docs/guides/style-and-coding.md` and
`docs/guides/validation-and-releases.md` also inform the handoff's pure
diagnostics and boundary tests in `src/ui/handoff.rs`,
`src/ui/tests/handoff.rs` and `src/ui/tests/settings_store.rs`. The tests use
Rust's existing runner, deterministic platform fakes and an isolated registry
key; live UAC and cross-integrity behavior require separate Windows validation.

This repository adapts those practices to Cargo's privacy model: unit tests
remain private child modules under `#[cfg(test)]` rather than becoming
integration-test APIs. The source-to-destination changes are the Rust unit-test
modules in `src/lib/*.rs`, `src/ui/*.rs`, and `src/cli/*.rs` to the corresponding
`src/*/tests/*.rs` files, and
`.github/scripts/sync-main.test.cjs` to
`tests/automation/sync-main.test.cjs`. No reference assets or code were copied.

For saved window placement, CODE-001's separation of pure decisions from
platform calls maps to `docs/guides/style-and-coding.md` at commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`, implemented in
`src/ui/placement.rs` and `src/ui/tests/placement.rs`, with registry access kept
in `src/ui/settings_store.rs`. The local adaptation uses deterministic geometry
tests and existing Windows APIs; no shared code or assets were copied.
