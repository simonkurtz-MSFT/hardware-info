'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

const root = path.resolve(__dirname, '../..');
const read = (relativePath) =>
  fs.readFileSync(path.join(root, relativePath), 'utf8');

test('CI uses caching, docs path filtering and ubuntu 26.04', () => {
  const workflow = read('.github/workflows/ci.yml');

  assert.doesNotMatch(workflow, /runs-on:\s*ubuntu-24\.04/);
  assert.match(workflow, /runs-on:\s*ubuntu-26\.04/);
  assert.match(workflow, /paths-ignore:/);
  assert.match(workflow, /- 'docs\/\*\*'/);
  assert.match(workflow, /- '\*\*\/\*\.md'/);
  assert.match(workflow, /actions\/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9/);
  assert.match(workflow, /rust-coverage-\$\{\{ runner\.os \}\}-nightly-2026-12-20-cargo-llvm-cov-0\.9\.4/);
  assert.doesNotMatch(workflow, /^  rust-coverage:/m);
});

test('release workflow caches builds and attests verified assets', () => {
  const workflow = read('.github/workflows/release.yml');

  assert.doesNotMatch(workflow, /runs-on:\s*ubuntu-24\.04/);
  assert.match(workflow, /runs-on:\s*ubuntu-26\.04/);
  assert.match(workflow, /actions\/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9/);
  assert.match(workflow, /attestations:\s*write/);
  assert.match(workflow, /id-token:\s*write/);
  assert.match(workflow, /actions\/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8/);
  assert.match(workflow, /subject-path:.*release-assets/);
});

test('repair workflow caches Cargo builds and dependency updates group actions', () => {
  const repair = read('.github/workflows/repair-msix.yml');
  const dependabot = read('.github/dependabot.yml');

  assert.match(repair, /actions\/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9/);
  assert.match(dependabot, /groups:/);
  assert.match(dependabot, /github-actions:/);
  assert.match(dependabot, /- '\*'/);
});
