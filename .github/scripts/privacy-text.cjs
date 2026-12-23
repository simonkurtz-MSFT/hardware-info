'use strict';

const fs = require('node:fs');

function plainText(markdown) {
  let inCode = false;
  const lines = markdown.split(/\r?\n/).flatMap((line) => {
    if (/^```/.test(line)) {
      inCode = !inCode;
      return [];
    }
    if (inCode) return [line];
    if (/^\|\s*-[- |]*\|$/.test(line)) return [];
    if (line.startsWith('|')) {
      const cells = line.slice(1, -1).split('|').map((cell) => cell.trim());
      if (cells[0] === 'Source' || cells[0] === 'Value') return [];
      line = `${cells[0]}: ${cells.slice(1).join(' - ')}`;
    }
    return [line
      .replace(/^#{1,6}\s+/, '')
      .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, label, target) => {
        if (target.startsWith('#')) return label;
        const url = target.startsWith('https://')
          ? target
          : `https://github.com/simonkurtz-MSFT/hardware-info/blob/main/docs/${target}`;
        return `${label} (${url})`;
      })
      .replace(/\*\*/g, '')
      .replace(/`/g, '')];
  });
  if (inCode) throw new Error('Unclosed code block in privacy policy');
  return lines.join('\r\n');
}

if (require.main === module) {
  if (process.argv.length !== 4) {
    throw new Error('Usage: node privacy-text.cjs <privacy.md> <privacy.txt>');
  }
  fs.writeFileSync(process.argv[3], plainText(fs.readFileSync(process.argv[2], 'utf8')), 'utf8');
}

module.exports = { plainText };
