/**
 * Release-input and artifact validation for the tag-triggered publication
 * workflow.
 *
 * Inputs are a SemVer version, Cargo metadata and a changelog. The script
 * creates release notes and verifies exact assets and SHA-256 checksums. It
 * never creates tags, publishes releases or downloads assets.
 */
'use strict';

const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

// Tags use SemVer without a v prefix or build metadata; Windows limits the core separately.
// Examples: 1.2.3 and 1.2.3-beta.1 (numeric prerelease identifiers are checked below).
const VERSION_PATTERN = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/;
// Examples: 0 and 01; the latter is rejected as a prerelease identifier below.
const NUMERIC_IDENTIFIER_PATTERN = /^\d+$/;

// These patterns target the repository's Cargo and Keep a Changelog formats, not arbitrary TOML or Markdown.
// Example section: [package]\nname = "hardware-info"\nversion = "1.2.3"\n
const MANIFEST_PACKAGE_PATTERN = /^\[package\][^\S\r\n]*\r?\n([\s\S]*?)(?=^\[|(?![\s\S]))/m;
// Example: version = "1.2.3-beta.1"
const MANIFEST_VERSION_PATTERN = /^version\s*=\s*"([^"]+)"\s*$/m;
// Example section: [[package]]\nname = "hardware-info"\nversion = "1.2.3"\n
const LOCK_PACKAGES_PATTERN = /^\[\[package\]\]\s*\r?\n([\s\S]*?)(?=^\[\[package\]\]|$(?![\s\S]))/gm;
// Example: name = "hardware-info"
const LOCK_PACKAGE_NAME_PATTERN = /^name = "hardware-info"\s*$/m;
// Example: version = "1.2.3-beta.1"
const LOCK_PACKAGE_VERSION_PATTERN = /^version = "([^"]+)"\s*$/m;
// Examples: ## [1.2.3] - 2026-01-01 and ## [Unreleased]
const CHANGELOG_HEADING_PATTERN = /^## \[([^\]]+)\](?: - (\d{4}-\d{2}-\d{2}))?\s*$/gm;
// Example matched prefix: ##  in ## [1.2.3] - 2026-01-01
const NEXT_VERSION_HEADING_PATTERN = /^## /m;
// Example matched prefix: ###  in ### Fixed
const CHANGE_CATEGORY_HEADING_PATTERN = /^### /m;
// Example: Fixed\n, after splitting at the category heading prefix.
const RELEASE_CATEGORY_PATTERN = /^(Added|Changed|Deprecated|Removed|Fixed|Security)[ \t]*\r?\n/;
// Example matched prefix: - F in - Fixed a problem.
const CHANGE_ENTRY_PATTERN = /^- \S/m;

function assertVersion(version) {
  const match = typeof version === 'string' && VERSION_PATTERN.exec(version);
  // JavaScript's $ can match before a trailing newline; a tag must match in full.
  if (!match || match[0] !== version ||
      match[4]?.split('.').some((part) => NUMERIC_IDENTIFIER_PATTERN.test(part) && part.length > 1 && part.startsWith('0'))) {
    throw new Error('Tag must be a stable or prerelease SemVer without a prefix or build metadata');
  }
  if (match.slice(1, 4).some((part) => BigInt(part) > 65535n)) {
    throw new Error('Windows executable version components must not exceed 65535');
  }
}

function isPrerelease(version) {
  assertVersion(version);
  return version.includes('-');
}

function validateInputs(version, manifest, lock, changelog) {
  assertVersion(version);
  const packageSection = manifest.match(MANIFEST_PACKAGE_PATTERN);
  const manifestVersion = packageSection?.[1].match(MANIFEST_VERSION_PATTERN)?.[1];
  const packages = [...lock.matchAll(LOCK_PACKAGES_PATTERN)];
  const ownPackages = packages.filter((entry) => LOCK_PACKAGE_NAME_PATTERN.test(entry[1]));
  const lockVersion = ownPackages[0]?.[1].match(LOCK_PACKAGE_VERSION_PATTERN)?.[1];
  if (manifestVersion !== version || ownPackages.length !== 1 || lockVersion !== version) {
    throw new Error('Tag, Cargo.toml package version and Cargo.lock package version must match');
  }
  const headings = [...changelog.matchAll(CHANGELOG_HEADING_PATTERN)];
  const matches = headings.filter((heading) => heading[1] === version);
  if (matches.length !== 1 || !matches[0][2]) {
    throw new Error('Changelog must contain exactly one dated heading for the tag');
  }
  const heading = matches[0];
  const start = heading.index + heading[0].length;
  const rest = changelog.slice(start);
  const next = rest.search(NEXT_VERSION_HEADING_PATTERN);
  const body = (next < 0 ? rest : rest.slice(0, next)).trim();
  const hasEntry = body.split(CHANGE_CATEGORY_HEADING_PATTERN).slice(1).some((section) =>
    RELEASE_CATEGORY_PATTERN.test(section) && CHANGE_ENTRY_PATTERN.test(section));
  if (!hasEntry) {
    throw new Error('Version-specific changelog notes must contain a change category and entry');
  }
  return `# Hardware Info ${version}\n\n${body}\n`;
}

function assetNames(version) {
  assertVersion(version);
  return [`hardware-info-${version}-windows-x64.zip`, `hardware-info-${version}-windows-arm64.zip`];
}

function hash(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}

function checksums(directory, version) {
  return assetNames(version).map((name) => `${hash(path.join(directory, name))}  ${name}`).join('\n') + '\n';
}

function verify(directory, version) {
  // Reject extra or missing assets as well as altered bytes before publication.
  const expected = [...assetNames(version), 'SHA256SUMS.txt'];
  const actual = fs.readdirSync(directory).sort();
  if (actual.join('\n') !== expected.sort().join('\n')) {
    throw new Error(`Expected exactly these release assets: ${expected.join(', ')}`);
  }
  if (fs.readFileSync(path.join(directory, 'SHA256SUMS.txt'), 'utf8') !== checksums(directory, version)) {
    throw new Error('Release asset checksums do not match');
  }
}

if (require.main === module) {
  try {
    const [command, version, directory] = process.argv.slice(2);
    if (command === 'prepare') {
      const read = (file) => fs.readFileSync(file, 'utf8');
      const notes = validateInputs(version, read('Cargo.toml'), read('Cargo.lock'), read('CHANGELOG.md'));
      fs.writeFileSync(directory, notes);
    } else if (command === 'prerelease') {
      console.log(isPrerelease(version));
    } else if (command === 'checksums') {
      fs.writeFileSync(path.join(directory, 'SHA256SUMS.txt'), checksums(directory, version));
      verify(directory, version);
    } else if (command === 'verify') {
      verify(directory, version);
    } else {
      throw new Error('Expected prepare, prerelease, checksums or verify');
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { assertVersion, isPrerelease, validateInputs, assetNames, checksums, verify };
