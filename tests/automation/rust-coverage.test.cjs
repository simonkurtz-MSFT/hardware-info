const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const coverage = require('../../.github/scripts/rust-coverage.cjs');

const root = path.resolve(__dirname, '../..');

function report(files) {
  return { data: [{ files }] };
}

function file(filename, lines, functions = { covered: 1, count: 1 }, branches = { covered: 1, count: 1 }) {
  return { filename: path.join(root, filename), summary: { lines, functions, branches } };
}

test('covers every eligible production source, including files with no executed lines', () => {
  const result = coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 83, count: 100 }, { covered: 1, count: 1 },
      { covered: 66, count: 100 }),
    file('src/ui/window.rs', { covered: 0, count: 0 }, { covered: 0, count: 0 }, { covered: 0, count: 0 }),
  ]), root, ['src/lib/device.rs', 'src/lib/lib.rs', 'src/ui/window.rs']);
  assert.equal(result.files, 3);
  assert.deepEqual(result.totals.lines, { covered: 83, count: 100 });
  assert.equal(result.fileCoverage[1].instrumented, false);
});

test('reports even zero line and branch coverage without imposing a floor', () => {
  const result = coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 0, count: 100 }, { covered: 0, count: 1 },
      { covered: 0, count: 100 }),
  ]), root, ['src/lib/device.rs']);
  const summary = coverage.formatSummary(result);
  assert.match(summary, /\| lines \| 0\/100 \(0\.00%\) \| 0\/100 \(0\.00%\) \|/);
  assert.match(summary, /\| branches \| 0\/100 \(0\.00%\) \| 0\/100 \(0\.00%\) \|/);
});

test('rounds coverage percentages to two decimal places', () => {
  const result = coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 1, count: 3 }),
  ]), root, ['src/lib/device.rs']);
  const summary = coverage.formatSummary(result);
  assert.match(summary, /\| lines \| 1\/3 \(33\.33%\) \| 1\/3 \(33\.33%\) \|/);
});

test('reports shared library totals without counting UI, CLI, or test files', () => {
  const result = coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 80, count: 100 }, { covered: 1, count: 2 },
      { covered: 6, count: 10 }),
    file('src/lib/nested/parser.rs', { covered: 10, count: 20 }, { covered: 2, count: 3 },
      { covered: 2, count: 4 }),
    file('src/ui/window.rs', { covered: 100, count: 100 }, { covered: 1, count: 1 },
      { covered: 4, count: 4 }),
    file('src/cli/main.rs', { covered: 100, count: 100 }),
    file('src/lib/tests/device.rs', { covered: 100, count: 100 }),
  ]), root, ['src/lib/device.rs', 'src/lib/nested/parser.rs', 'src/ui/window.rs', 'src/cli/main.rs']);
  assert.deepEqual(result.libraryTotals, {
    lines: { covered: 90, count: 120 },
    functions: { covered: 3, count: 5 },
    branches: { covered: 8, count: 14 },
  });
  assert.deepEqual(result.totals.lines, { covered: 290, count: 320 });
});

test('rejects incomplete production coverage instead of reporting misleading totals', () => {
  assert.throws(() => coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 100, count: 100 }),
  ]), root, ['src/lib/device.rs', 'src/ui/window.rs']), /omits production source files/);
});

test('workflow keeps Rust tests required and coverage collection and upload optional', () => {
  const workflow = fs.readFileSync(path.join(root, '.github', 'workflows', 'ci.yml'), 'utf8');
  const x64Job = workflow.split('  windows-x64:')[1].split('  windows-arm64-build:')[0];
  const requiredJob = x64Job.split('      - name: Cache Rust coverage tooling')[0];
  const coverageJob = x64Job.split('      - name: Cache Rust coverage tooling')[1];
  // Dispatch tests separately prove validate runs both ordinary and Store tests.
  assert.match(requiredJob, /- run: \.\\start\.ps1 validate/);
  assert.doesNotMatch(requiredJob, /continue-on-error/);
  for (const id of ['coverage_toolchain', 'coverage_collector', 'coverage', 'coverage_artifact']) {
    const step = coverageJob.split(/      - name: /).find(part =>
      new RegExp(`^\\s*[^\\n]*\\r?\\n\\s*id: ${id}\\r?$`, 'm').test(part));
    assert.ok(step, `missing step ${id}`);
    assert.match(step, /^        continue-on-error: true$/m);
  }
  assert.match(coverageJob, /rust-coverage-\$\{\{ runner\.os \}\}-nightly-2026-12-20-cargo-llvm-cov-0\.9\.4/);
  assert.match(coverageJob, /if: steps\.coverage-cache\.outputs\.cache-hit == 'true' \|\| steps\.coverage_collector\.outcome == 'success'/);
  assert.match(coverageJob, /if: steps\.coverage\.outcome == 'success'/);
  assert.match(coverageJob, /if: steps\.coverage\.outcome != 'success'[\s\S]*?::warning::Rust coverage is unavailable/);
});

test('rejects malformed or empty LLVM reports', () => {
  assert.throws(() => coverage.parseCoverageReport('{'), /malformed JSON/);
  assert.throws(() => coverage.parseCoverageReport('{"data":[]}'), /missing LLVM coverage data/);
  assert.throws(() => coverage.checkCoverage(report([
    { ...file('src/lib/device.rs', { covered: 1, count: 1 }), summary: {} },
  ]), root, ['src/lib/device.rs']), /invalid lines counts/);
});

test('rejects missing report files', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'hardware-info-coverage-'));
  try {
    assert.throws(
      () => coverage.readCoverageReport(path.join(directory, 'missing.json')),
      /Coverage report is missing/,
    );
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

test('fails when the coverage run discovers no Rust tests', () => {
  assert.throws(
    () => coverage.parseTestCount('test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;'),
    /discovered no tests/,
  );
});
