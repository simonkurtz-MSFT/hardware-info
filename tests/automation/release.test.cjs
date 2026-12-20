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

test('accepts only stable numeric Windows-compatible tags', () => {
  for (const tag of ['0.1.0', '1.2.3', '0.0.0']) assert.doesNotThrow(() => release.assertVersion(tag));
  for (const tag of ['v1.2.3', '1.2', '01.2.3', '1.2.3-rc.1', '1.2.3+build', '1.2.3extra', '65536.0.0', '1.2.3\n']) {
    assert.throws(() => release.assertVersion(tag), tag);
  }
});

test('requires matching manifest, lockfile and reviewed version notes', () => {
  assert.match(release.validateInputs('1.2.3', manifest, lock, notes), /Fixed a problem/);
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
  assert.throws(() => release.verify(dir, '1.2.3'), /checksums/);
  fs.writeFileSync(path.join(dir, x64), 'x64');
  fs.writeFileSync(path.join(dir, 'extra.zip'), '');
  assert.throws(() => release.verify(dir, '1.2.3'), /exactly/);
});

test('validation failure returns a nonzero process status', () => {
  const script = path.resolve(__dirname, '../../.github/scripts/release.cjs');
  const result = spawnSync(process.execPath, [script, 'prepare', 'v1.2.3', path.join(os.tmpdir(), 'unused-notes.md')]);
  assert.notEqual(result.status, 0);
});
