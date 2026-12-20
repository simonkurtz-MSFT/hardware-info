const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const toolchain = 'nightly-2026-12-20';
const reportRelativePath = path.join('target', 'llvm-cov', 'rust-coverage.json');
const thresholds = { lines: 83, branches: 66 };
const sourceRoots = ['src/lib', 'src/ui', 'src/cli'];
const metrics = ['lines', 'functions', 'branches'];
const nonExecutableSources = new Set(['src/lib/lib.rs']);

function productionSources(root) {
  const sources = [];
  function visit(directory) {
    for (const entry of fs.readdirSync(path.join(root, directory), { withFileTypes: true })) {
      const relative = path.posix.join(directory, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== 'tests') visit(relative);
      } else if (entry.isFile() && entry.name.endsWith('.rs')) {
        sources.push(relative);
      }
    }
  }
  for (const sourceRoot of sourceRoots) visit(sourceRoot);
  return sources.sort();
}

function sourcePath(root, filename) {
  const relative = path.relative(root, path.resolve(root, filename)).split(path.sep).join('/');
  return relative.startsWith('../') || path.isAbsolute(relative) ? null : relative;
}

function isProductionSource(filename) {
  return filename.endsWith('.rs') &&
    sourceRoots.some(root => filename.startsWith(`${root}/`)) &&
    !filename.split('/').includes('tests');
}

function parseTestCount(output) {
  const resultPattern = /^test result: (?:ok|FAILED)\.\s+(\d+) passed;\s+(\d+) failed;\s+(\d+) ignored;/gm;
  let discovered = 0;
  let match;
  while ((match = resultPattern.exec(output)) !== null) {
    discovered += Number(match[1]) + Number(match[2]) + Number(match[3]);
  }
  if (discovered === 0) throw new Error('Rust coverage run discovered no tests.');
  return discovered;
}

function parseCoverageReport(text) {
  let report;
  try {
    report = JSON.parse(text);
  } catch (error) {
    throw new Error(`Coverage report is malformed JSON: ${error.message}`);
  }
  if (!report || !Array.isArray(report.data) || report.data.length === 0 ||
      report.data.some(data => !data || !Array.isArray(data.files))) {
    throw new Error('Coverage report is missing LLVM coverage data or file summaries.');
  }
  return report;
}

function readCoverageReport(reportPath) {
  let text;
  try {
    text = fs.readFileSync(reportPath, 'utf8');
  } catch (error) {
    if (error.code === 'ENOENT') throw new Error(`Coverage report is missing: ${reportPath}`);
    throw error;
  }
  return parseCoverageReport(text);
}

function checkCoverage(report, root, expectedSources, floors = thresholds) {
  const files = new Map();
  for (const data of report.data) {
    for (const file of data.files) {
      if (typeof file.filename !== 'string' || !file.summary) {
        throw new Error('Coverage report contains a malformed file summary.');
      }
      const relative = sourcePath(root, file.filename);
      if (!relative || !isProductionSource(relative)) continue;
      if (files.has(relative)) throw new Error(`Coverage report lists ${relative} more than once.`);
      files.set(relative, file.summary);
    }
  }

  const missing = expectedSources.filter(source =>
    !files.has(source) && !nonExecutableSources.has(source));
  if (missing.length > 0) {
    throw new Error(`Coverage report omits production source files: ${missing.join(', ')}`);
  }
  const expected = new Set(expectedSources);
  const unexpected = [...files.keys()].filter(source => !expected.has(source));
  if (unexpected.length > 0) {
    throw new Error(`Coverage report contains unexpected production source files: ${unexpected.join(', ')}`);
  }
  if (expectedSources.length === 0) throw new Error('No eligible Rust production source files were found.');

  const emptyTotals = () => Object.fromEntries(metrics.map(metric => [metric, { covered: 0, count: 0 }]));
  const totals = emptyTotals();
  const libraryTotals = emptyTotals();
  for (const source of expectedSources) {
    const summary = files.get(source) ?? Object.fromEntries(
      metrics.map(metric => [metric, { covered: 0, count: 0 }]),
    );
    if (!files.has(source)) {
      const contents = fs.readFileSync(path.join(root, source), 'utf8')
        .replace(/\/\/.*|\/\*[\s\S]*?\*\//g, '');
      if (/\bfn\s+[A-Za-z_]\w*/.test(contents)) {
        throw new Error(`${source} contains functions but has no coverage report entry.`);
      }
    }
    for (const metric of metrics) {
      const counts = summary[metric];
      if (!counts || !Number.isSafeInteger(counts.count) || counts.count < 0 ||
          !Number.isSafeInteger(counts.covered) || counts.covered < 0 ||
          counts.covered > counts.count) {
        throw new Error(`Coverage report has invalid ${metric} counts for ${source}.`);
      }
      totals[metric].covered += counts.covered;
      totals[metric].count += counts.count;
      if (source.startsWith('src/lib/')) {
        libraryTotals[metric].covered += counts.covered;
        libraryTotals[metric].count += counts.count;
      }
    }
  }

  for (const metric of metrics) {
    const { covered, count } = totals[metric];
    if (count === 0) throw new Error(`Coverage report has no measurable ${metric}.`);
    const floor = metric === 'lines' || metric === 'branches' ? floors[metric] : null;
    if (floor != null) {
      if (typeof floor !== 'number' || !Number.isFinite(floor) ||
          floor < 0 || floor > 100 || Math.abs(floor * 100 - Math.round(floor * 100)) > 1e-8) {
        throw new Error(`Coverage floor for ${metric} must be a percentage with at most two decimals.`);
      }
      const floorBasisPoints = Math.round(floor * 100);
      if (covered * 10000 < count * floorBasisPoints) {
        throw new Error(
          `${metric}: ${covered}/${count} (${(covered / count * 100).toFixed(4)}%) is below ${floor}%.`,
        );
      }
    }
  }

  const fileCoverage = expectedSources.map(source => {
    const summary = files.get(source) ?? Object.fromEntries(
      metrics.map(metric => [metric, { covered: 0, count: 0 }]),
    );
    return {
      source,
      instrumented: files.has(source),
      ...Object.fromEntries(metrics.map(metric => [metric, summary[metric]])),
    };
  });
  return { files: expectedSources.length, fileCoverage, totals, libraryTotals };
}

function runCoverage(root) {
  const reportPath = path.join(root, reportRelativePath);
  fs.mkdirSync(path.dirname(reportPath), { recursive: true });
  fs.rmSync(reportPath, { force: true });

  const args = [
    `+${toolchain}`, 'llvm-cov', '--locked', '--all-targets', '--branch',
    '--summary-only', '--json', '--output-path', reportPath,
  ];
  const result = spawnSync('cargo', args, {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    windowsHide: true,
  });
  if (result.stdout) process.stdout.write(result.stdout);
  if (result.stderr) process.stderr.write(result.stderr);
  if (result.error) throw new Error(`Could not run cargo llvm-cov: ${result.error.message}`);
  if (result.status !== 0) throw new Error(`cargo llvm-cov failed with exit code ${result.status}.`);

  const testCount = parseTestCount(`${result.stdout}\n${result.stderr}`);
  const report = readCoverageReport(reportPath);
  const coverage = checkCoverage(report, root, productionSources(root));
  console.log(`Rust tests discovered: ${testCount}; eligible production files: ${coverage.files}`);
  console.log('Eligible Rust production source coverage:');
  for (const file of coverage.fileCoverage) {
    const values = metrics.map(metric => {
      const { covered, count } = file[metric];
      return `${metric} ${file.instrumented ? `${covered}/${count}` : 'n/a (no executable code)'}`;
    });
    console.log(`  ${file.source}: ${values.join(', ')}`);
  }
  for (const metric of metrics) {
    const { covered, count } = coverage.totals[metric];
    const percentage = (covered / count * 100).toFixed(4);
    const floor = thresholds[metric];
    console.log(
      `${metric}: ${covered}/${count} (${percentage}%)${floor === undefined ? '' : `; floor ${floor}%`}`,
    );
  }
  console.log('Shared Rust library coverage (src/lib):');
  for (const metric of metrics) {
    const { covered, count } = coverage.libraryTotals[metric];
    const percentage = count === 0 ? 'n/a' : `${(covered / count * 100).toFixed(4)}%`;
    console.log(`  ${metric}: ${covered}/${count} (${percentage})`);
  }
}

if (require.main === module) {
  try {
    runCoverage(path.resolve(__dirname, '../..'));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = {
  checkCoverage,
  parseCoverageReport,
  parseTestCount,
  productionSources,
  readCoverageReport,
};
