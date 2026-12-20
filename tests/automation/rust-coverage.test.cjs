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
    file('src/lib/device.rs', { covered: 82, count: 100 }, { covered: 1, count: 1 },
      { covered: 64, count: 100 }),
    file('src/ui/window.rs', { covered: 0, count: 0 }, { covered: 0, count: 0 }, { covered: 0, count: 0 }),
  ]), root, ['src/lib/device.rs', 'src/lib/lib.rs', 'src/ui/window.rs']);
  assert.equal(result.files, 3);
  assert.deepEqual(result.totals.lines, { covered: 82, count: 100 });
  assert.equal(result.fileCoverage[1].instrumented, false);
});

test('fails instead of passing when line coverage falls below its floor', () => {
  assert.throws(() => coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 8199, count: 10000 }),
  ]), root, ['src/lib/device.rs']), /lines: 8199\/10000 .* is below 82%/);
});

test('enforces the measured branch floor without rounding', () => {
  assert.throws(() => coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 100, count: 100 }, { covered: 1, count: 1 },
      { covered: 6399, count: 10000 }),
  ]), root, ['src/lib/device.rs']), /branches: 6399\/10000 .* is below 64%/);
});

test('fails closed when the report omits a production source file', () => {
  assert.throws(() => coverage.checkCoverage(report([
    file('src/lib/device.rs', { covered: 100, count: 100 }),
  ]), root, ['src/lib/device.rs', 'src/ui/window.rs']), /omits production source files/);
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
