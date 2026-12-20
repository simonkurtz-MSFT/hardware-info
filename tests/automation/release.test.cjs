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
// Example: prerelease=$(node .github/scripts/release.cjs prerelease "$VERSION")
const CLASSIFICATION_COMMAND_PATTERN = /prerelease=\$\(node \.github\/scripts\/release\.cjs prerelease "\$VERSION"\)/;
// Example: PRERELEASE: ${{ needs.validate.outputs.prerelease }}
const PUBLISH_INPUT_PATTERN = /PRERELEASE: \$\{\{ needs\.validate\.outputs\.prerelease \}\}/;
// Example: the indented release_flags=() through gh release create lines, before gh release upload.
const CREATE_RELEASE_BLOCK_PATTERN = /          release_flags=\(\)\n[\s\S]*?(?=          gh release upload)/;
// Example: Invalid prerelease designation
const INVALID_DESIGNATION_PATTERN = /Invalid prerelease designation/;
// Example: gh release edit "$VERSION" --repo "$REPOSITORY" --draft=false --latest=false
const PUBLISH_WITHOUT_LATEST_PATTERN = /gh release edit "\$VERSION" [^\n]*--draft=false --latest=false/;
// Example: Release asset checksums do not match
const CHECKSUM_ERROR_PATTERN = /checksums/;
// Example: Expected exactly these release assets
const ASSET_SET_ERROR_PATTERN = /exactly/;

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

test('requires matching manifest, lockfile and reviewed version notes', () => {
  assert.match(release.validateInputs('1.2.3', manifest, lock, notes), CHANGE_NOTE_PATTERN);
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

test('publishing uses the validated designation and never selects Latest', () => {
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/release.yml'), 'utf8');
  assert.match(workflow, VALIDATED_OUTPUT_PATTERN);
  assert.match(workflow, CLASSIFICATION_COMMAND_PATTERN);
  assert.match(workflow, PUBLISH_INPUT_PATTERN);
  const create = workflow.match(CREATE_RELEASE_BLOCK_PATTERN)?.[0];
  assert.ok(create);
  // Execute the actual workflow fragment with gh replaced by an argument recorder.
  for (const [designation, expectedFlag] of [['true', true], ['false', false], ['invalid', null]]) {
    const result = spawnSync('bash', ['-c', `set -euo pipefail\ngh() { printf '%s\\n' "$@"; }\n${create}`], {
      encoding: 'utf8',
      env: { ...process.env, PRERELEASE: designation, VERSION: '1.2.3', REPOSITORY: 'owner/repo' },
    });
    if (expectedFlag === null) {
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, INVALID_DESIGNATION_PATTERN);
    } else {
      assert.equal(result.status, 0, result.stderr);
      const args = result.stdout.trim().split('\n');
      assert.ok(args.includes('--draft'));
      assert.ok(args.includes('--latest=false'));
      assert.equal(args.includes('--prerelease'), expectedFlag);
    }
  }
  assert.match(workflow, PUBLISH_WITHOUT_LATEST_PATTERN);
});

test('release signing covers both executables and architectures before packaging', () => {
  const workflow = fs.readFileSync(path.resolve(__dirname, '../../.github/workflows/release.yml'), 'utf8');
  const sign = workflow.split('\n  sign:\n')[1]?.split('\n  package:\n')[0];
  const build = workflow.split('\n  build:\n')[1]?.split('\n  sign:\n')[0];
  const pack = workflow.split('\n  package:\n')[1]?.split('\n  publish:\n')[0];
  assert.ok(build && sign && pack);
  assert.doesNotMatch(build, /id-token: write/);
  assert.doesNotMatch(pack, /id-token: write/);
  assert.match(sign, /id-token: write/);
  assert.match(sign, /environment: release-signing/);
  for (const arch of ['x64', 'arm64']) {
    for (const exe of ['hardware-info.exe', 'hardware-info-cli.exe']) {
      assert.ok(sign.includes(`signing-input\\${arch}\\${exe}`), `${arch} ${exe}`);
    }
  }
  assert.match(sign, /timestamp-rfc3161:/);
  assert.ok(sign.indexOf('Sign release executables') < sign.indexOf('Verify signed executables'));
  assert.ok(sign.indexOf('Verify signed executables') < sign.indexOf('name: signed-executables'));
  assert.match(pack, /needs: \[validate, ci, sign\]/);
  assert.match(pack, /needs\.sign\.outputs\.expected-subject/);
  const packageScript = fs.readFileSync(path.resolve(__dirname, '../../.github/scripts/package-release.ps1'), 'utf8');
  assert.ok(packageScript.indexOf('verify-signatures.ps1') < packageScript.indexOf('Compress-Archive'));
  assert.ok(packageScript.lastIndexOf('verify-signatures.ps1') < packageScript.indexOf('release.cjs checksums'));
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

test('validation failure returns a nonzero process status', () => {
  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  const result = spawnSync(process.execPath, [script, 'prepare', 'v1.2.3', path.join(os.tmpdir(), 'unused-notes.md')]);
  assert.notEqual(result.status, 0);
});
