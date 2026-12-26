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
// Existing releases may use a v prefix or build metadata; neither affects stable precedence.
const STABLE_RELEASE_PATTERN = /^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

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

function isLatestStable(version, pages) {
  assertVersion(version);
  if (!Array.isArray(pages) || pages.some((page) => !Array.isArray(page))) {
    throw new Error('Invalid paginated GitHub releases response');
  }
  const candidate = version.split('-')[0].split('.').map(BigInt);
  let latest = !isPrerelease(version);
  for (const page of pages) {
    for (const entry of page) {
      if (!entry || typeof entry.tag_name !== 'string' ||
          typeof entry.draft !== 'boolean' || typeof entry.prerelease !== 'boolean') {
        throw new Error('Invalid GitHub release record');
      }
      if (entry.draft || entry.prerelease) continue;
      const match = STABLE_RELEASE_PATTERN.exec(entry.tag_name);
      if (!match || match[0] !== entry.tag_name) continue;
      const existing = match.slice(1, 4).map(BigInt);
      for (let i = 0; i < 3; i++) {
        if (existing[i] !== candidate[i]) {
          if (existing[i] > candidate[i]) latest = false;
          break;
        }
        if (i === 2) latest = false;
      }
    }
  }
  return latest;
}

function isLatestStableTag(version, tags) {
  assertVersion(version);
  if (isPrerelease(version)) return false;
  if (typeof tags !== 'string') {
    throw new Error('Merged tag list must be a string');
  }
  const candidate = version.split('.').map(BigInt);
  let latest = true;
  for (const tag of tags.split(/\r?\n/)) {
    const match = STABLE_RELEASE_PATTERN.exec(tag);
    if (!match || match[0] !== tag) continue;
    const existing = match.slice(1, 4).map(BigInt);
    for (let i = 0; i < 3; i++) {
      if (existing[i] !== candidate[i]) {
        if (existing[i] > candidate[i]) latest = false;
        break;
      }
      if (i === 2) {
        break;
      }
    }
  }
  return latest;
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
  return `${body}\n`;
}

function assetNames(version, includeStorePackages = false) {
  assertVersion(version);
  if (typeof includeStorePackages !== 'boolean') {
    throw new Error('Store package selection must be true or false');
  }
  if (includeStorePackages && isPrerelease(version)) {
    throw new Error('Microsoft Store packages require a stable version');
  }
  const names = [`hardware-info-${version}-windows-x64.zip`, `hardware-info-${version}-windows-arm64.zip`];
  if (includeStorePackages) {
    names.push(`hardware-info-${version}-windows-x64.msix`, `hardware-info-${version}-windows-arm64.msix`);
  }
  return names;
}

function hash(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}

function checksums(directory, version, includeStorePackages = false) {
  return assetNames(version, includeStorePackages)
    .map((name) => `${hash(path.join(directory, name))}  ${name}`).join('\n') + '\n';
}

function verify(directory, version, includeStorePackages = false) {
  // Reject extra or missing assets as well as altered bytes before publication.
  const expected = [...assetNames(version, includeStorePackages), 'SHA256SUMS.txt'];
  const actual = fs.readdirSync(directory).sort();
  if (actual.join('\n') !== expected.sort().join('\n')) {
    throw new Error(`Expected exactly these release assets: ${expected.join(', ')}`);
  }
  if (fs.readFileSync(path.join(directory, 'SHA256SUMS.txt'), 'utf8') !== checksums(directory, version, includeStorePackages)) {
    throw new Error('Release asset checksums do not match');
  }
}

if (require.main === module) {
  try {
    const [command, version, directory, storePackages] = process.argv.slice(2);
    const storeSelection = command === 'asset-names' ? directory : storePackages;
    if (storeSelection !== undefined && !['true', 'false'].includes(storeSelection)) {
      throw new Error('Store package selection must be true or false');
    }
    const includeStorePackages = storeSelection === 'true';
    if (command === 'prepare') {
      const read = (file) => fs.readFileSync(file, 'utf8');
      const notes = validateInputs(version, read('Cargo.toml'), read('Cargo.lock'), read('CHANGELOG.md'));
      fs.writeFileSync(directory, notes);
    } else if (command === 'prerelease') {
      console.log(isPrerelease(version));
    } else if (command === 'latest-stable') {
      console.log(isLatestStable(version, JSON.parse(fs.readFileSync(directory, 'utf8'))));
    } else if (command === 'latest-stable-tag') {
      console.log(isLatestStableTag(version, fs.readFileSync(directory, 'utf8')));
    } else if (command === 'asset-names') {
      console.log(assetNames(version, includeStorePackages).join('\n'));
    } else if (command === 'checksums') {
      fs.writeFileSync(path.join(directory, 'SHA256SUMS.txt'), checksums(directory, version, includeStorePackages));
      verify(directory, version, includeStorePackages);
    } else if (command === 'verify') {
      verify(directory, version, includeStorePackages);
    } else {
      throw new Error('Expected prepare, prerelease, latest-stable, asset-names, checksums or verify');
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { assertVersion, isPrerelease, isLatestStable, isLatestStableTag, validateInputs, assetNames, checksums, verify };
