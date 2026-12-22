#!/usr/bin/env node
'use strict';

const path = require('node:path');
const fs = require('node:fs');
const { spawnSync } = require('node:child_process');

const root = path.resolve(__dirname, '../..');
const targets = { x64: 'x86_64-pc-windows-msvc', arm64: 'aarch64-pc-windows-msvc' };
const help = `Hardware Info developer CLI
Usage: node .github/scripts/dev.cjs <command> [options] [-- application arguments]

  doctor                 Inspect Rust and installed targets (no changes)
  restore                Fetch locked dependencies (network access)
  fmt                    Check formatting without rewriting files
  lint [--target x64|arm64]  Run Clippy on all targets
  test                   Run Rust and automation tests on the host
  build [--target x64|arm64] [--release]  Build both applications
  gui|cli [--release] [-- arguments]      Run an application on the host
  validate               Run CI's host formatting, lint, docs and tests

Examples:
  node .github/scripts/dev.cjs build --target arm64 --release
  node .github/scripts/dev.cjs cli --release -- --help
Use -- before application arguments; no installation is performed automatically.
Cargo may download missing dependencies, including during validation.
`;

function parse(args) {
  if (!args.length || (args.length === 1 && ['help', '--help', '-h'].includes(args[0]))) {
    return { command: 'help' };
  }
  const [command, ...rest] = args;
  if (!['doctor', 'restore', 'fmt', 'lint', 'test', 'build', 'gui', 'cli', 'validate'].includes(command)) {
    throw new Error(`Unknown command '${command}'. Use --help.`);
  }
  let target;
  let release = false;
  let forwarded = [];
  for (let i = 0; i < rest.length; i++) {
    const arg = rest[i];
    if (arg === '--' && ['gui', 'cli'].includes(command)) {
      forwarded = rest.slice(i + 1);
      break;
    }
    if (arg === '--release' && ['build', 'gui', 'cli'].includes(command) && !release) {
      release = true;
    } else if (arg === '--target' && ['build', 'lint'].includes(command) && !target) {
      target = rest[++i];
      if (!Object.hasOwn(targets, target)) throw new Error('Expected --target x64 or arm64.');
    } else {
      throw new Error(`Invalid argument '${arg}' for ${command}. Use --help.`);
    }
  }
  return { command, target: target && targets[target], release, forwarded };
}

function checkedRun(executable, args, options, run) {
  const result = run(executable, args, options);
  if (result.error) {
    throw new Error(`Could not run ${executable}: ${result.error.message}. Install the required tool and retry.`);
  }
  if (result.status !== 0) {
    const error = new Error(`${executable} failed (${result.signal || result.status}).`);
    error.exitCode = result.status || 1;
    throw error;
  }
  return result;
}

function dispatch(args, { run = spawnSync, cwd = root, log = console.log } = {}) {
  const request = parse(args);
  if (request.command === 'help') {
    log(help);
    return;
  }
  const env = { ...process.env, RUSTUP_AUTO_INSTALL: '0' };
  const options = { cwd, env, stdio: 'inherit', shell: false };
  const exec = (executable, childArgs, extra = {}) =>
    checkedRun(executable, childArgs, { ...options, ...extra }, run);
  const toolchainFile = fs.readFileSync(path.join(root, 'rust-toolchain.toml'), 'utf8');
  const channel = /^channel\s*=\s*"([^"]+)"/m.exec(toolchainFile)?.[1];
  if (!channel) throw new Error('Cannot read the pinned channel from rust-toolchain.toml.');
  const cargo = (...childArgs) => exec('rustup', ['run', channel, 'cargo', ...childArgs]);
  if (request.target) {
    const result = exec('rustup', ['target', 'list', '--installed', '--toolchain', channel],
      { encoding: 'utf8', stdio: 'pipe' });
    if (!result.stdout.split(/\r?\n/).includes(request.target)) {
      throw new Error(`Rust target ${request.target} is not installed. Install it explicitly with rustup target add ${request.target} --toolchain ${channel}.`);
    }
  }
  const lint = () => cargo('clippy', '--locked', '--all-targets',
    ...(request.target ? ['--target', request.target] : []), '--', '-D', 'warnings');
  const tests = () => {
    cargo('test', '--locked');
    exec(process.execPath, ['--test', 'tests/automation']);
  };
  switch (request.command) {
    case 'doctor':
      exec('rustup', ['toolchain', 'list']);
      exec('rustup', ['target', 'list', '--installed', '--toolchain', channel]);
      exec('rustup', ['component', 'list', '--installed', '--toolchain', channel]);
      cargo('--version');
      break;
    case 'restore': cargo('fetch', '--locked'); break;
    case 'fmt': cargo('fmt', '--all', '--', '--check'); break;
    case 'lint': lint(); break;
    case 'test': tests(); break;
    case 'build':
      cargo('build', '--locked', ...(request.target ? ['--target', request.target] : []),
        ...(request.release ? ['--release'] : []));
      break;
    case 'gui':
    case 'cli':
      cargo('run', '--locked', '--bin', request.command === 'gui' ? 'hardware-info' : 'hardware-info-cli',
        ...(request.release ? ['--release'] : []), '--', ...request.forwarded);
      break;
    case 'validate':
      cargo('fmt', '--all', '--', '--check');
      lint();
      exec('rustup', ['run', channel, 'cargo', 'doc', '--locked', '--no-deps'],
        { env: { ...env, RUSTDOCFLAGS: '-D warnings' } });
      tests();
      break;
  }
}

if (require.main === module) {
  try {
    dispatch(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = error.exitCode || 1;
  }
}

module.exports = { dispatch, parse, root };
