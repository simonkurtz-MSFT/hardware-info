'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { spawnSync } = require('node:child_process');
const { dispatch, root } = require('../../.github/scripts/dev.cjs');

function fixture(results = []) {
  const calls = [];
  const run = (exe, args, options) => {
    calls.push({ exe, args, options });
    return results.shift() || { status: 0, stdout: '' };
  };
  return { calls, run };
}

test('help is offline and does not invoke child processes', () => {
  const f = fixture();
  let output;
  dispatch(['--help'], { run: f.run, log: text => { output = text; } });
  assert.match(output, /validate/);
  assert.deepEqual(f.calls, []);
});

test('rejects unknown commands and invalid arguments before running anything', () => {
  const f = fixture();
  for (const args of [['nope'], ['test', '--release'], ['build', '--target', 'bad'],
    ['gui', '--help'], ['build', '--release', '--release']]) {
    assert.throws(() => dispatch(args, { run: f.run }), /Unknown command|Invalid argument|Expected --target/);
  }
  assert.deepEqual(f.calls, []);
  const result = spawnSync(process.execPath, [path.join(root, '.github', 'scripts', 'dev.cjs'), 'unknown'],
    { cwd: path.parse(root).root, encoding: 'utf8' });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Unknown command/);
});

test('forwards application arguments as separate literal arguments from the repository root', () => {
  const f = fixture();
  dispatch(['cli', '--release', '--', 'space value', '&not-a-command'], { run: f.run });
  assert.deepEqual(f.calls[0].args.slice(0, 3), ['run', '1.91.0', 'cargo']);
  assert.deepEqual(f.calls[0].args.slice(3), ['run', '--locked', '--bin', 'hardware-info-cli', '--release',
    '--', 'space value', '&not-a-command']);
  assert.equal(f.calls[0].options.cwd, root);
  assert.equal(f.calls[0].options.shell, false);
  assert.equal(f.calls[0].options.env.RUSTUP_AUTO_INSTALL, '0');
});

test('checks selected targets before building and diagnoses missing toolchains', () => {
  const f = fixture([{ status: 0, stdout: 'x86_64-pc-windows-msvc\n' }]);
  assert.throws(() => dispatch(['build', '--target', 'arm64'], { run: f.run }), /rustup target add aarch64/);
  assert.equal(f.calls.length, 1);
  const installed = fixture([{ status: 0, stdout: 'aarch64-pc-windows-msvc\n' }]);
  dispatch(['build', '--target', 'arm64', '--release'], { run: installed.run });
  assert.deepEqual(installed.calls[1].args.slice(3), ['build', '--locked', '--target', 'aarch64-pc-windows-msvc', '--release']);
});

test('reports missing tools and preserves child failure codes without continuing validation', () => {
  assert.throws(() => dispatch(['doctor'], { run: () => ({ error: new Error('ENOENT') }) }), /Install the required tool/);
  const f = fixture([{ status: 17 }]);
  assert.throws(() => dispatch(['validate'], { run: f.run }), error => error.exitCode === 17);
  assert.equal(f.calls.length, 1);
  assert.throws(() => dispatch(['fmt'], { run: () => ({ status: null, signal: 'SIGINT' }) }),
    error => error.exitCode === 1 && /SIGINT/.test(error.message));
});

test('validation runs the required checks and stops before application launch', () => {
  const f = fixture();
  dispatch(['validate'], { run: f.run });
  assert.deepEqual(f.calls.map(call => call.args[3] || call.args[0]),
    ['fmt', 'clippy', 'doc', 'test', '--test']);
  assert.equal(f.calls[2].options.env.RUSTDOCFLAGS, '-D warnings');
});

test('restore is explicit and uses the locked dependency graph', () => {
  const f = fixture();
  dispatch(['restore'], { run: f.run });
  assert.deepEqual(f.calls[0].args.slice(3), ['fetch', '--locked']);
});

test('resolves a repository path containing spaces independently of the caller directory', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'hardware info dev '));
  try {
    const scripts = path.join(directory, '.github', 'scripts');
    fs.mkdirSync(scripts, { recursive: true });
    const script = path.join(scripts, 'dev.cjs');
    fs.copyFileSync(path.join(root, '.github', 'scripts', 'dev.cjs'), script);
    fs.copyFileSync(path.join(root, 'rust-toolchain.toml'), path.join(directory, 'rust-toolchain.toml'));
    const result = spawnSync(process.execPath, [script, '--help'], { cwd: path.parse(root).root, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /developer CLI/);
    const copied = require(script);
    const f = fixture();
    copied.dispatch(['fmt'], { run: f.run });
    assert.equal(f.calls[0].options.cwd, directory);
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});
