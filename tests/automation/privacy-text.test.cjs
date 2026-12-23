'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { plainText } = require('../../.github/scripts/privacy-text.cjs');

// Positive tests
test('renders policy headings, tables, links and commands as readable text', () => {
  const markdown = [
    '# Privacy', '', 'See **[Sensors](sensors.md#fan)** and [this section](#privacy).',
    '| Source | Used for |', '| --- | --- |', '| `Read` | Local data |',
    '```powershell', 'Get-Item `', '```', '',
  ].join('\n');
  assert.equal(plainText(markdown), [
    'Privacy', '', 'See Sensors (https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/sensors.md#fan) and this section.',
    'Read: Local data', 'Get-Item `', '',
  ].join('\r\n'));
});

test('renders the maintained policy without losing its main disclosures', () => {
  const source = fs.readFileSync(path.resolve(__dirname, '../../docs/privacy.md'), 'utf8');
  const text = plainText(source);
  for (const phrase of ['Privacy Policy', 'Hardware information', 'Settings and clipboard',
    'Release checks', 'off by default', 'public IP address', 'administrator access']) {
    assert.ok(text.includes(phrase), phrase);
  }
  assert.doesNotMatch(text, /^#{1,6} |^\||\*\*|```/m);
});

// Negative tests
test('fails when arguments or the source policy are missing', () => {
  const script = path.resolve(__dirname, '../../.github/scripts/privacy-text.cjs');
  assert.notEqual(spawnSync(process.execPath, [script]).status, 0);
  assert.notEqual(spawnSync(process.execPath, [script, 'missing-policy.md', 'unused-policy.txt']).status, 0);
  assert.equal(fs.existsSync('unused-policy.txt'), false);
});

test('rejects an unclosed code block instead of omitting policy text', () => {
  assert.throws(() => plainText('# Privacy\n```powershell\nGet-Item'), /Unclosed code block/);
});
