# Releases

The release workflow publishes Windows x64 and ARM64 ZIP archives for an existing, approved stable or prerelease tag. It can also build unsigned x64 and ARM64 MSIX packages for Store submission
when the reserved Partner Center identity is configured. It does not create tags, sign binaries or submit packages to the Store. Publishing and creating or pushing a tag require explicit owner
approval. This process does not change the app's offline behavior.

## Release preparation agent

Select the repository's **Release preparer** custom agent and request a specific version, for example: "Prepare a release PR for `1.0.0-beta.2`." The agent prepares the manifest, lockfile and
changelog for review and runs the available checks. The About version, CLI version and executable metadata are derived from the manifest at build time.

Preparation and publication are separate requests. "Prepare" means PR preparation only; "create", "publish" or "tag" requires the exact version and exact merged commit or an unambiguous instruction
to use the currently merged preparation commit. A merged PR is not itself a tag or GitHub release.

The agent does not merge or publish as part of preparation. Tagging the reviewed merged commit requires separate explicit approval and starts the release workflow. The agent profile guides behavior;
GitHub permissions, branch protections and human review remain necessary controls. Availability depends on the Copilot client and its access to the agent profile.

## Prepare

1. Review the changes and release notes. Set `package.version` in `Cargo.toml` to the intended `major.minor.patch` or prerelease such as `major.minor.patch-beta.1`, update `Cargo.lock` using Cargo,
   and add exactly one dated `## [<version>] - YYYY-MM-DD` section to `CHANGELOG.md`. Use Keep a Changelog categories with nonempty entries. Include applicable fixes, limitations and upgrade guidance;
   automation cannot decide whether those notes are complete. Order populated category headings as Added, Changed, Deprecated, Removed, Fixed, Security. Release-note bodies must not contain
   an h1 (`#`) title because GitHub shows the release title separately.
   For a stable release, identify the previous published stable SemVer version by version precedence, not the Latest badge; if none exists, start at the beginning. Review all changes and each
   prerelease section since that version, and accumulate all applicable entries into the stable section. Reconcile superseded entries with the final behavior; retain every historical section.
   Prerelease sections describe changes since the previous release in their channel. The validator checks the section's structure, not its completeness; a reviewer must check the full range.
2. Merge the reviewed preparation into `main`. Run the checks in [development.md](development.md), and run `cargo test --locked` on native ARM64 hardware before release when available. CI only
   cross-lints ARM64; the release packaging job cross-builds it.
3. After approval, identify and verify the exact commit on `main`, confirm that the version tag and release do not already exist, then create and push the tag. For example, substituting the approved
   commit and version:

   ```powershell
   git tag 1.2.3 <approved-commit>
   git push origin refs/tags/1.2.3
   ```

For a prerelease, use the complete version in the manifest, lockfile, changelog heading and tag, for example `1.2.3-beta.1`. To promote it, review and merge a new preparation commit for `1.2.3`, then
create a new stable tag after approval; never rename or move the prerelease tag.

Never move or reuse a published tag. Tags pushed by `GITHUB_TOKEN` ordinarily do not trigger another push workflow. An automated tag producer needs an explicitly supported trigger and appropriately
scoped authorization; none is configured here.

## Workflow and outputs

Every pushed tag is checked; stable `major.minor.patch` and SemVer prerelease tags (such as `1.2.3-alpha`, `1.2.3-beta.1` and `1.2.3-rc.1`) pass. Tags have no `v` prefix or build metadata; numeric
identifiers cannot have leading zeroes. Each core component must also fit the Windows version-resource limit of 65535. The tag must resolve to the checked-out commit in `main` history and match both
Cargo version records. The workflow reuses CI for that commit, builds both architectures, checks executable architecture and version metadata, and smoke-tests the unpacked x64 CLI. The ARM64 archive
is inspected but not run. Pull request CI does not build distributable release executables, and a merge to `main` does not start CI or release packaging. Tests can still compile test executables.

The ZIP assets are `hardware-info-<version>-windows-x64.zip`,
`hardware-info-<version>-windows-arm64.zip` and `SHA256SUMS.txt`. Each archive contains
`Hardware Info.exe`, `Hardware Info CLI.exe`, `LICENSE`, `README.md`, and plain-text `license.txt`
and `privacy.txt` files at the archive root; no `docs` directory is bundled. The packager copies
`LICENSE` to `license.txt` and generates `privacy.txt` from `docs/privacy.md` so packaged text
tracks its maintained source. Verify the downloaded archives against the checksums before use.
Release notes are copied from the version's reviewed changelog section.

The archive-content checks adapt `docs/guides/release-management.md` from the private best-practices
collection at commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`; no reference assets were copied.

Both executables have the embedded thermometer icon. Explorer shows `.exe` extensions when file-name extensions are enabled. A desktop shortcut can be named `Hardware Info` regardless of that setting.
The release archives name the terminal executable `Hardware Info CLI.exe`. Cargo source builds retain the `hardware-info.exe` and `hardware-info-cli.exe` filenames.

The publishing job verifies the tag and checksums, creates a draft, uploads and downloads the assets for byte verification, and publishes only after all gates succeed. Builds use read-only
permissions; only publishing can write releases. Prereleases are marked as GitHub prereleases from draft creation through publication and do not become Latest. On publication every stable
release is explicitly marked Latest, including an older maintenance release. Release titles are exactly `v<version>`, without the product name.

## Microsoft Store MSIX packages

The Store package contains the Hardware Info window executable and plain-text `license.txt` and
`privacy.txt` files, not the CLI. The privacy text is rendered from `docs/privacy.md` during
packaging, and About opens that local packaged copy. The `microsoft-store` Cargo feature builds a separate standard-user variant: it always
starts at medium integrity,
ignores a saved Administrator preference, removes the Run as menu, and cannot launch either privilege handoff. The ordinary ZIP builds retain their existing behavior. This distinction is required
because Microsoft says Store apps requiring elevation for any functionality are not accepted
([desktop packaging requirements](https://learn.microsoft.com/windows/msix/desktop/desktop-to-uwp-prepare)).

The release job produces `hardware-info-<version>-windows-x64.msix` and `hardware-info-<version>-windows-arm64.msix` only when the tagged stable version is strictly newer than every stable SemVer
tag already merged into `main` and all four repository Actions variables are set:
`STORE_PACKAGE_NAME`, `STORE_PACKAGE_PUBLISHER`, `STORE_DISPLAY_NAME`, and `STORE_PUBLISHER_DISPLAY_NAME`. Copy these values exactly from the app's reserved name and **Product identity** page in
Partner Center; they are package metadata, not secrets. If none are configured, releases continue to contain the existing ZIP assets only. A partial configuration stops packaging rather than
silently producing incomplete packages.

The package manifest uses `runFullTrust` and the Windows SDK's `MakeAppx.exe`; it includes package logo assets derived from the maintained 300-pixel source at
`packaging/Assets/StoreIcon.png`. The packager downsamples that artwork to the manifest's 44, 50 and 150-pixel PNG assets with high-quality bicubic and smoothing settings. Microsoft signs MSIX
packages during Store submission, so these packages are intended for Partner Center and are not signed for direct sideloading. Prereleases and older maintenance releases do not emit MSIX
packages. The release verifier includes any produced packages in the exact asset set and `SHA256SUMS.txt`.

The workflow reads all pages of GitHub releases and compares numeric SemVer components, ignoring drafts, prereleases and non-SemVer tags. It accepts a leading `v` and ignores build metadata when
comparing existing releases; an equal version is not newer. The GitHub Latest badge is not used. Failed or malformed release lookups stop the release rather than guessing. The check is repeated before
draft creation and publication when MSIX files were built; an independently published release can still race the final check. The existing ZIP release workflow and Latest badge behavior are unchanged.

For an already-published stable release that is missing both Store packages, a repository owner can dispatch the **Repair published stable release MSIX** workflow. It requires the exact immutable
tag, an explicit `UPLOAD_MSIX_<version>` confirmation, all four Store identity variables, and a clean build with no existing MSIX assets. It downloads the existing ZIP assets and checksum manifest,
builds both MSIX packages, replaces only the checksum manifest, and appends the missing packages. It never replaces an existing Store package or republishes a release.

Before submission, install and test each architecture's package on a clean Windows 11 device under a standard user, run the Windows App Certification Kit, and verify update and uninstall behavior.
Partner Center also requires the Store listing, screenshots, age rating and a privacy-policy URL. The package identity is configured in repository Actions variables, but this worktree has no Partner
Center account access and does not configure the Store listing. The workflow prepares packages for owner-reviewed Partner Center submission; it does not contact Partner Center or publish the app.

## Failure and retry

Runs for the same tag are serialized; GitHub may replace a pending run with a newer pending run. A failed build never publishes. An upload or verification failure can leave a draft with partial
assets. Any existing release, including a draft, makes a retry stop rather than overwrite it. Inspect the Actions log, the exact tag commit, draft notes and assets. After owner approval, an operator
may delete an unpublished failed draft and rerun the workflow for the unchanged tag; never delete or overwrite a published release to retry. If the tag moved, stop and investigate instead of moving it
back automatically. Tag protection and restricting release writes are still necessary: checks cannot make a concurrent external tag or draft mutation atomic.

## Shared guidance

The private best-practices collection's `docs/guides/release-management.md` and `docs/guides/validation-and-releases.md` were reviewed at full commit `dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Their
release and validation guidance is adapted here and in `.github/workflows/release.yml`; no template code was copied. This project uses Cargo as its version authority and Windows archives/MSIX packages
rather than the collection's example packaging. The optional Store package extension adapts that guidance in `packaging/AppxManifest.xml`, `.github/scripts/package-msix.ps1`,
`.github/scripts/package-release.ps1`, `.github/scripts/release.cjs`, `.github/workflows/release.yml` and `tests/automation/release.test.cjs`. No reference assets or code were copied. The prerelease
extension adapts the same guidance in `.github/scripts/release.cjs`, `.github/workflows/release.yml` and `tests/automation/release.test.cjs`. The
collection's `docs/guides/copilot-customization.md` also informs `.github/agents/release-preparer.agent.md`: the local profile adapts its task-specific role, approval boundaries and validation
guidance to this repository's release workflow, including the `v<version>` title convention. No agent template was copied.
