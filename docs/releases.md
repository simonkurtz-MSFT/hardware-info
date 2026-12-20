# Releases

The release workflow publishes Windows x64 and ARM64 archives for an existing,
approved stable or prerelease tag. It requires Azure Artifact Signing for both
executables and does not create tags or publish packages elsewhere. Publishing
and creating or pushing a tag require explicit owner approval. Signing occurs
in the release infrastructure and does not change the app's offline behavior.

## Signing prerequisites

Before creating a release tag, the owner must separately approve any paid
resources and configure the following; this repository does not provision them:

1. An Azure Artifact Signing account in a supported region, a successfully
   validated individual or organization identity, and a **Public Trust**
   certificate profile. Public Trust Test and private profiles do not establish
   public Windows trust. See the [Microsoft quickstart](https://learn.microsoft.com/azure/artifact-signing/quickstart).
   Eligibility and identity validation are Microsoft's decisions.
2. A GitHub `release-signing` environment configured with required reviewers
   and release-tag restrictions, plus protected release tags and a protected
   main branch. Check that the selected GitHub plan supports and enforces these
   controls; an environment name alone does not provide protection.
3. An Entra application with a GitHub OIDC federated credential restricted to
   the exact repository and `release-signing` environment subject, and the
   **Artifact Signing Certificate Profile Signer** role scoped as narrowly as
   Azure allows. See [Microsoft's OIDC instructions](https://github.com/Azure/artifact-signing-action/blob/v2.0.0/docs/OIDC.md).
   Restrict who can change workflows, environment configuration and tag
   protection: an environment-scoped credential is not inherently limited to
   this workflow. No client secret or exported private signing key is needed.
4. In the `release-signing` environment, set GitHub secrets `AZURE_CLIENT_ID`,
   `AZURE_TENANT_ID` and `AZURE_SUBSCRIPTION_ID`, and variables
   `ARTIFACT_SIGNING_ENDPOINT`, `ARTIFACT_SIGNING_ACCOUNT`,
   `ARTIFACT_SIGNING_PROFILE` and `SIGNING_CERTIFICATE_SUBJECT`. The endpoint
   must be the account's HTTPS `*.codesigning.azure.net` regional endpoint.
   The expected subject must exactly match Windows' full signer certificate
   subject string, including ordering and punctuation; obtain and independently
   review it from the validated Public Trust profile. It is not a certificate
   thumbprint, because Artifact Signing rotates short-lived certificates.

Microsoft's [pricing page](https://azure.microsoft.com/pricing/details/artifact-signing/)
lists paid tiers; it does not list a free Artifact Signing tier. Billing starts
when the account is created, and an eligible Azure free-account credit is
separate. Check current prices, availability and eligibility before approval.
No signing identity or live signing run has been configured or verified by this
change. A missing setting, authentication failure, untrusted signature, missing
timestamp or unexpected subject blocks packaging and publication. Ordinary
local builds remain unsigned. A valid signature does not guarantee SmartScreen
reputation or eliminate Windows warnings.

## Release preparation agent

Select the repository's **Release preparer** custom agent and request a specific
version, for example: "Prepare a release PR for `1.0.0-beta.2`." The agent
prepares the manifest, lockfile and changelog for review and runs the available
checks. The About version, CLI version and executable metadata are derived from
the manifest at build time.

The agent does not merge or publish as part of preparation. Tagging the reviewed
merged commit requires separate explicit approval and starts the release
workflow. The agent profile guides behavior; GitHub permissions, branch
protections and human review remain necessary controls. Availability depends on
the Copilot client and its access to the agent profile.

## Prepare

1. Review the changes and release notes. Set `package.version` in `Cargo.toml`
   to the intended `major.minor.patch` or prerelease such as
   `major.minor.patch-beta.1`, update `Cargo.lock` using Cargo,
   and add exactly one dated `## [<version>] - YYYY-MM-DD` section to
   `CHANGELOG.md`. Use Keep a Changelog categories with nonempty entries.
   Include applicable fixes, limitations and upgrade guidance; automation cannot
   decide whether those notes are complete.
2. Merge the reviewed preparation into `main`. Run the checks in
   [development.md](development.md), and run `cargo test --locked` on native
   ARM64 hardware before release when available. The hosted ARM64 job only
   cross-lints and cross-builds.
3. After approval, identify and verify the exact commit on `main`, confirm that
   the version tag and release do not already exist, then create and push the
   tag. For example, substituting the approved commit and version:

   ```powershell
   git tag 1.2.3 <approved-commit>
   git push origin refs/tags/1.2.3
   ```

For a prerelease, use the complete version in the manifest, lockfile, changelog
heading and tag, for example `1.2.3-beta.1`. To promote it, review and merge a
new preparation commit for `1.2.3`, then create a new stable tag after approval;
never rename or move the prerelease tag.

Never move or reuse a published tag. Tags pushed by `GITHUB_TOKEN` ordinarily
do not trigger another push workflow. An automated tag producer needs an
explicitly supported trigger and appropriately scoped authorization; none is
configured here.

## Workflow and outputs

Every pushed tag is checked; stable `major.minor.patch` and SemVer prerelease
tags (such as `1.2.3-alpha`, `1.2.3-beta.1` and `1.2.3-rc.1`) pass. Tags have
no `v` prefix or build metadata; numeric identifiers cannot have leading
zeroes. Each core component must also fit the Windows version-resource limit of 65535.
The tag must resolve to the checked-out commit in `main` history and match
both Cargo version records. The workflow reuses CI for that commit, builds both
architectures, then signs each executable with SHA-256 and an RFC 3161
timestamp. The signing job alone has OIDC permission; build and packaging
jobs do not. Windows checks the embedded signature, timestamp, certificate
subject and trust before and after archiving. The workflow verifies executable
architecture, version metadata, icon and packaged bytes and smoke-tests the
unpacked x64 CLI. The ARM64 archive is inspected but not run.

The assets are `hardware-info-<version>-windows-x64.zip`,
`hardware-info-<version>-windows-arm64.zip`, and `SHA256SUMS.txt`. Each archive
contains `hardware-info.exe`, `hardware-info-cli.exe`, `LICENSE`, `README.md`,
`docs/privacy.md`, and `docs/sensors.md`. Verify the downloaded archives against
the checksums before use. The release notes are copied from the version's
reviewed changelog section.

Checksums cover the archives containing the signed executables. The publishing
job verifies the tag and checksums, creates a draft, uploads and
downloads the assets for byte verification, and publishes only after all gates
succeed. Build and packaging jobs use read-only permissions; signing has only
the additional OIDC permission, and only publishing can write releases.
Prereleases are marked as GitHub prereleases from draft creation through
publication. The workflow explicitly opts out of setting GitHub's Latest
designation for both stable and prerelease versions, so an older maintenance
release cannot displace a newer release. Any Latest change requires a separate
deliberate decision.

## Failure and retry

Runs for the same tag are serialized; GitHub may replace a pending run with a
newer pending run. A failed build never publishes. An upload or verification
failure can leave a draft with partial assets. Any existing release, including a
draft, makes a retry stop rather than overwrite it. Inspect the Actions log,
the exact tag commit, draft notes and assets. After owner approval, an operator
may delete an unpublished failed draft and rerun the workflow for the unchanged
tag; never delete or overwrite a published release to retry. If the tag moved,
stop and investigate instead of moving it back automatically. Tag protection
and restricting release writes are still necessary: checks cannot make a
concurrent external tag or draft mutation atomic.

## Shared guidance

The private best-practices collection's `docs/guides/release-management.md`
and `docs/guides/validation-and-releases.md` were reviewed at full commit
`dd47d8962eeb21d6b3e151dcebfafcad4b5712cc`. Their release and validation
guidance is adapted here and in `.github/workflows/release.yml`; no template
code was copied. This project uses Cargo as its version authority and Windows
archives rather than the collection's example packaging. The prerelease
extension adapts the same guidance in `.github/scripts/release.cjs`,
`.github/workflows/release.yml` and `tests/automation/release.test.cjs`.
The collection's `docs/guides/copilot-customization.md` also informs
`.github/agents/release-preparer.agent.md`: the local profile adapts its
task-specific role, approval boundaries and validation guidance to this
repository's release workflow. No agent template was copied.
The same collection's `docs/guides/github-workflows.md` informed the pinned
actions, separated job permissions and OIDC design in the release workflow.
