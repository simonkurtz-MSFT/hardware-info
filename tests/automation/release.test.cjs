'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const release = require('../../.github/scripts/release.cjs');

const manifest = '[package]\nname = "hardware-info"\nversion = "1.2.3"\n\n[dependencies]\n';
const lock = 'version = 4\n\n[[package]]\nname = "hardware-info"\nversion = "1.2.3"\n';
const notes = '# Changelog\n\n## [Unreleased]\n\n## [1.2.3] - 2026-01-01\n\n### Fixed\n\n- Fixed a problem.\n';

// Example: Fixed a problem
const CHANGE_NOTE_PATTERN = /Fixed a problem/;
// Example: prerelease: ${{ steps.validate.outputs.prerelease }}
const VALIDATED_OUTPUT_PATTERN = /prerelease: \$\{\{ steps\.validate\.outputs\.prerelease \}\}/;
// Example: prerelease="$(node .github/scripts/release.cjs prerelease "$VERSION")"
const CLASSIFICATION_COMMAND_PATTERN = /prerelease="\$\(node \.github\/scripts\/release\.cjs prerelease "\$VERSION"\)"/;
// Example: PRERELEASE: ${{ needs.validate.outputs.prerelease }}
const PUBLISH_INPUT_PATTERN = /PRERELEASE: \$\{\{ needs\.validate\.outputs\.prerelease \}\}/;
// Example: the indented release_flags=() through gh release create lines, before gh release upload.
const CREATE_RELEASE_BLOCK_PATTERN = /          release_flags=\(\)\n[\s\S]*?(?=          gh release upload)/;
// Example: Invalid prerelease designation
const INVALID_DESIGNATION_PATTERN = /Invalid prerelease designation/;
// Capture the publication command separately so the designation can be exercised without uploading.
const PUBLISH_RELEASE_PATTERN = /          gh release edit "\$VERSION" [^\n]*--draft=false --latest="\$latest"/;
// Example: Release asset checksums do not match
const CHECKSUM_ERROR_PATTERN = /checksums/;
// Example: Expected exactly these release assets
const ASSET_SET_ERROR_PATTERN = /exactly/;

test('only tag-triggered release packaging builds distributable executables', () => {
  const ci = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/ci.yml'), 'utf8');
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/release.yml'), 'utf8');
  const packageScript = fs.readFileSync(path.resolve(__dirname, '../../.github/scripts/package-release.ps1'), 'utf8');
  const ciTriggers = ci.match(/^on:\n([\s\S]*?)(?=^\S)/m)?.[1];
  assert.ok(ciTriggers);
  assert.match(ciTriggers, /^  pull_request:/m);
  assert.match(ciTriggers, /^  workflow_call:/m);
  assert.doesNotMatch(ciTriggers, /^  push:/m);
  assert.doesNotMatch(ci, /cargo build\b/);
  assert.match(workflow, /^  push:\n    tags: \['\*'\]/m);
  assert.match(workflow, /uses: \.\/\.github\/workflows\/ci\.yml/);
  assert.match(workflow, /run: \.github\\scripts\\package-release\.ps1/);
  assert.match(packageScript, /cargo build --release --locked --target \$arch\.Target/);
});

test('accepts stable and prerelease SemVer tags with Windows-compatible core versions', () => {
  for (const tag of ['0.1.0', '1.2.3', '0.0.0', '1.2.3-alpha', '1.2.3-beta.1', '65535.0.0-rc.0', '1.2.3-01a', '1.2.3-alpha-beta']) {
    assert.doesNotThrow(() => release.assertVersion(tag));
  }
  for (const tag of ['v1.2.3', '1.2', '01.2.3', '1.2.3+build', '1.2.3-alpha+build', '1.2.3extra', '65536.0.0', '1.65536.0-rc', '1.2.3-', '1.2.3-rc..1', '1.2.3-rc.01', '1.2.3-01', '1.2.3-α', '1.2.3\n']) {
    assert.throws(() => release.assertVersion(tag), tag);
  }
});

test('classifies only valid prerelease tags for publishing', () => {
  assert.equal(release.isPrerelease('1.2.3'), false);
  assert.equal(release.isPrerelease('1.2.3-alpha'), true);
  assert.equal(release.isPrerelease('1.2.3-rc.1'), true);
  assert.throws(() => release.isPrerelease('1.2.3-rc.01'));
  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  for (const [tag, expected] of [['1.2.3', 'false'], ['1.2.3-beta.1', 'true']]) {
    const result = spawnSync(process.execPath, [script, 'prerelease', tag], { encoding: 'utf8' });
    assert.equal(result.status, 0);
    assert.equal(result.stdout.trim(), expected);
  }
});

test('Store icon source is a 300-pixel square and package generation does not resample executable extraction', () => {
  const packager = fs.readFileSync(path.resolve(__dirname, '../../.github/scripts/package-msix.ps1'), 'utf8');
  assert.match(packager, /privacy-text\.cjs/);
  assert.match(packager, /privacy\.txt/);
  assert.match(packager, /docs\\privacy\.md/);
  assert.match(packager, /packaging\\Assets\\StoreIcon\.png/);
  assert.match(packager, /Width -ne 300/);
  assert.match(packager, /HighQualityBicubic/);
  assert.doesNotMatch(packager, /ExtractAssociatedIcon/);

  const png = fs.readFileSync(path.resolve(__dirname, '../../packaging/Assets/StoreIcon.png'));
  assert.equal(png.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
  assert.equal(png.readUInt32BE(16), 300);
  assert.equal(png.readUInt32BE(20), 300);
});

test('Store packages are restricted to a new highest published stable SemVer', (t) => {
  const record = (tag_name, overrides = {}) => ({ tag_name, draft: false, prerelease: false, ...overrides });
  const pages = [
    [record('1.9.9'), record('1.11.0-alpha'), record('8.0.0', { draft: true })],
    [record('2.0.0', { prerelease: true }), record('not-a-version'), record('v1.10.0+build.42')],
  ];
  assert.equal(release.isLatestStable('1.10.1', pages), true);
  assert.equal(release.isLatestStable('1.10.0', pages), false);
  assert.equal(release.isLatestStable('1.2.0', pages), false);
  assert.equal(release.isLatestStable('1.10.1-beta.1', pages), false);
  assert.equal(release.isLatestStable('0.0.0', [[]]), true);
  assert.equal(release.isLatestStable('65535.0.0', [[record('65536.0.0')]]), false);
  assert.throws(() => release.isLatestStable('1.0.0', {}), /response/);
  assert.throws(() => release.isLatestStable('1.0.0', [[{ tag_name: '1.0.0' }]]), /record/);
  assert.throws(() => release.isLatestStable('invalid', [[]]), /SemVer/);
  assert.equal(release.isLatestStableTag('1.3.2', '1.3.2\n1.3.1\n1.3.0\n'), true);
  assert.equal(release.isLatestStableTag('1.3.1', '1.3.2\n1.3.1\n'), false);
  assert.equal(release.isLatestStableTag('1.3.2-beta.1', '1.3.1\n'), false);
  assert.equal(release.isLatestStableTag('1.3.2', 'v1.3.2+build.1\n1.3.1\n'), true);
  assert.throws(() => release.isLatestStableTag('1.3.2', null), /tag list/);

  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hardware-release-list-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const json = path.join(dir, 'releases.json');
  fs.writeFileSync(json, JSON.stringify(pages));
  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  const result = spawnSync(process.execPath, [script, 'latest-stable', '1.10.1', json], { encoding: 'utf8' });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), 'true');
  fs.writeFileSync(json, '{');
  assert.notEqual(spawnSync(process.execPath, [script, 'latest-stable', '1.10.1', json]).status, 0);
});

test('release workflow gates Store packaging and verifies downloaded MSIX assets', () => {
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/release.yml'), 'utf8');
  const packager = fs.readFileSync(path.resolve(__dirname, '../../.github/scripts/package-release.ps1'), 'utf8');
  assert.match(workflow, /gh api --paginate --slurp "repos\/\$REPOSITORY\/releases\?per_page=100"/);
  assert.match(workflow, /tag_latest="\$\(node \.github\/scripts\/release\.cjs latest-stable-tag "\$VERSION" "\$RUNNER_TEMP\/merged-tags\.txt"\)"/);
  assert.match(workflow, /STORE_LATEST_STABLE: \$\{\{ needs\.validate\.outputs\.tag_latest \}\}/);
  assert.match(packager, /\$env:STORE_LATEST_STABLE -eq 'true'/);
  assert.match(packager, /Prereleases cannot produce Microsoft Store packages/);
  assert.equal((workflow.match(/^\s+check_store_latest$/gm) ?? []).length, 2);
  assert.match(workflow, /--pattern '\*\.msix'/);
  assert.match(workflow, /verify "\$VERSION" "\$RUNNER_TEMP\/downloaded" "\$STORE_PACKAGES"/);
});

test('published-release repair workflow requires explicit confirmation and refuses existing packages', () => {
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/repair-msix.yml'), 'utf8');
  const script = fs.readFileSync(path.resolve(__dirname, '../../.github/scripts/repair-msix.ps1'), 'utf8');
  assert.match(workflow, /workflow_dispatch:/);
  assert.match(workflow, /UPLOAD_MSIX_<version>/);
  assert.match(workflow, /repair-msix\.ps1/);
  assert.match(script, /UPLOAD_MSIX_\$Version/);
  assert.match(script, /MSIX repair refuses to replace an existing Store package/);
  assert.match(script, /A Store package appeared while repair was running/);
  assert.match(script, /verify \$Version \$repairDirectory false/);
  assert.match(script, /checksums \$Version \$repairDirectory true/);
  assert.match(script, /release upload \$Version/);
});

test('requires matching manifest, lockfile and reviewed version notes', () => {
  const stableNotes = release.validateInputs('1.2.3', manifest, lock, notes);
  assert.match(stableNotes, CHANGE_NOTE_PATTERN);
  assert.doesNotMatch(stableNotes, /^#\s/m);
  const prerelease = '1.2.3-beta.1';
  assert.match(release.validateInputs(prerelease, manifest.replace('1.2.3', prerelease),
    lock.replace('1.2.3', prerelease), notes.replace('1.2.3', prerelease)), CHANGE_NOTE_PATTERN);
  assert.throws(() => release.validateInputs(prerelease, manifest, lock, notes));
  for (const [m, l, n] of [
    [manifest.replace('1.2.3', '1.2.4'), lock, notes],
    [manifest, lock.replace('1.2.3', '1.2.4'), notes],
    [manifest, lock, notes.replace('1.2.3', '1.2.4')],
    [manifest, lock, notes.replace(' - 2026-01-01', '')],
    [manifest, lock, notes.replace('- Fixed a problem.', '')],
    [manifest, lock, notes.replace('- Fixed a problem.', '### Other\n\n- Not a release entry.')],
    [manifest, lock, notes + '\n## [1.2.3] - 2026-01-01\n'],
  ]) assert.throws(() => release.validateInputs('1.2.3', m, l, n));
});

test('publishing selects Latest for stable versions but not prereleases', () => {
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/release.yml'), 'utf8');
  assert.match(workflow, VALIDATED_OUTPUT_PATTERN);
  assert.match(workflow, CLASSIFICATION_COMMAND_PATTERN);
  assert.match(workflow, PUBLISH_INPUT_PATTERN);
  const create = workflow.match(CREATE_RELEASE_BLOCK_PATTERN)?.[0];
  assert.ok(create);
  const publish = workflow.match(PUBLISH_RELEASE_PATTERN)?.[0];
  assert.ok(publish);
  // Execute the actual workflow fragment with gh replaced by an argument recorder.
  const version = '1.2.3';
  for (const [designation, expectedFlag] of [['true', true], ['false', false], ['invalid', null]]) {
    const result = spawnSync('bash', ['-c', `set -euo pipefail\ngh() { printf 'CALL\\n'; printf '%s\\n' "$@"; }\n${create}\n${publish}`], {
      encoding: 'utf8',
      env: { ...process.env, PRERELEASE: designation, VERSION: version, REPOSITORY: 'owner/repo' },
    });
    if (expectedFlag === null) {
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, INVALID_DESIGNATION_PATTERN);
    } else {
      assert.equal(result.status, 0, result.stderr);
      const calls = result.stdout.trim().split('CALL\n').filter(Boolean).map((call) => call.trim().split('\n'));
      assert.equal(calls.length, 2);
      const [creation, publication] = calls;
      assert.ok(creation.includes('--draft'));
      assert.ok(creation.includes('--latest=false'));
      assert.equal(creation.includes('--prerelease'), expectedFlag);
      assert.equal(creation[creation.indexOf('--title') + 1], `v${version}`);
      assert.ok(publication.includes('--draft=false'));
      assert.ok(publication.includes(`--latest=${!expectedFlag}`));
    }
  }
});

test('requires exactly the named assets and checks their bytes', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hardware-release-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const [x64, arm64] = release.assetNames('1.2.3');
  fs.writeFileSync(path.join(dir, x64), 'x64');
  assert.throws(() => release.checksums(dir, '1.2.3'));
  fs.writeFileSync(path.join(dir, arm64), 'arm64');
  fs.writeFileSync(path.join(dir, 'SHA256SUMS.txt'), release.checksums(dir, '1.2.3'));
  assert.doesNotThrow(() => release.verify(dir, '1.2.3'));
  fs.writeFileSync(path.join(dir, x64), 'modified');
  assert.throws(() => release.verify(dir, '1.2.3'), CHECKSUM_ERROR_PATTERN);
  fs.writeFileSync(path.join(dir, x64), 'x64');
  fs.writeFileSync(path.join(dir, 'extra.zip'), '');
  assert.throws(() => release.verify(dir, '1.2.3'), ASSET_SET_ERROR_PATTERN);
});

test('Store packages are optional stable-only assets covered by the release checksums', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'hardware-store-release-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const zipNames = release.assetNames('1.2.3');
  const allNames = release.assetNames('1.2.3', true);
  assert.equal(zipNames.length, 2);
  assert.deepEqual(allNames.slice(0, 2), zipNames);
  assert.ok(allNames.includes('hardware-info-1.2.3-windows-x64.msix'));
  assert.ok(allNames.includes('hardware-info-1.2.3-windows-arm64.msix'));
  assert.throws(() => release.assetNames('1.2.3-beta.1', true), /stable version/);

  for (const name of allNames) fs.writeFileSync(path.join(dir, name), name);
  fs.writeFileSync(path.join(dir, 'SHA256SUMS.txt'), release.checksums(dir, '1.2.3', true));
  assert.doesNotThrow(() => release.verify(dir, '1.2.3', true));
  assert.throws(() => release.verify(dir, '1.2.3'), ASSET_SET_ERROR_PATTERN);
  fs.writeFileSync(path.join(dir, allNames[2]), 'changed package');
  assert.throws(() => release.verify(dir, '1.2.3', true), CHECKSUM_ERROR_PATTERN);

  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  const result = spawnSync(process.execPath, [script, 'asset-names', '1.2.3', 'true'], { encoding: 'utf8' });
  assert.equal(result.status, 0);
  assert.deepEqual(result.stdout.trim().split('\n'), allNames);
});

test('validation failure returns a nonzero process status', () => {
  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  const result = spawnSync(process.execPath, [script, 'prepare', 'v1.2.3', path.join(os.tmpdir(), 'unused-notes.md')]);
  assert.notEqual(result.status, 0);
});
