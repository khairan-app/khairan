import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { plainLine, READ_CHARS, readLine } from '../plainLine';

// The core's `plain_line` (`crates/khairan-core/src/db/plain_line.rs`) follows the same cases.
type Case = { line: string; text: string };
const cases: Case[] = JSON.parse(readFileSync(join(__dirname, '../../../../../fixtures/notes/plain-lines.json'), 'utf8'));

describe('plainLine', () => {
  it('has the shared cases', () => expect(cases.length).toBeGreaterThan(30));
  it.each(cases)('$line', ({ line, text }) => {
    expect(plainLine(line)).toBe(text);
  });
});

describe('plainLine reads a line up to its first READ_CHARS characters', () => {
  // As the core's test: characters (code points), not UTF-16 units; a mark past them is left as typed.
  it('cuts after them', () => {
    expect(plainLine('é'.repeat(READ_CHARS - 1) + ' **gras**')).toBe('é'.repeat(READ_CHARS - 1));
    expect(plainLine('𝄞'.repeat(READ_CHARS + 5))).toBe('𝄞'.repeat(READ_CHARS));
    expect(plainLine('\ufeff' + 'x'.repeat(READ_CHARS))).toBe('x'.repeat(READ_CHARS));
    expect(plainLine('**a** ' + 'x'.repeat(2 * READ_CHARS))).toBe('a ' + 'x'.repeat(READ_CHARS - 6));
    const link = `[label](${'x'.repeat(READ_CHARS)})`;
    expect(plainLine(link)).toBe(link.slice(0, READ_CHARS));
  });
});

describe('plainLine reads a line in linear time', () => {
  // As the core's test: the time per character stays flat from 8 KiB to 64 KiB, whatever the line repeats.
  const shapes: Record<string, (n: number) => string> = {
    mixed: (n) => '**a** [b](c) `d` '.repeat(n / 17),
    brackets: (n) => '['.repeat(n),
    images: (n) => '![a]'.repeat(n / 4),
    angles: (n) => '<a'.repeat(n / 2),
    'open links': (n) => '[a]('.repeat(n / 4),
    parentheses: (n) => '('.repeat(n / 2) + ')'.repeat(n / 2),
    backticks: (n) => Array.from({ length: n }, (_, k) => '`'.repeat((k % 50) + 1) + 'x').join('').slice(0, n),
    headings: (n) => '# '.repeat(n / 4) + 'x' + '#'.repeat(n / 2),
    quotes: (n) => '> '.repeat(n / 4) + '1'.repeat(n / 2),
    bullets: (n) => '- '.repeat(n / 2),
    'inner spaces': (n) => 'a' + ' '.repeat(n) + 'b',
    'inner hashes': (n) => '# a' + '#'.repeat(n) + 'x',
    'nested brackets': (n) => '['.repeat(n / 2) + ']'.repeat(n / 2) + '(x)',
  };
  const perChar = (line: string) => {
    let best = Infinity;
    for (let k = 0; k < 3; k++) {
      const start = performance.now();
      readLine(line);
      best = Math.min(best, (performance.now() - start) / line.length);
    }
    return best;
  };
  for (const [name, shape] of Object.entries(shapes)) {
    it(name, () => {
      const small = perChar(shape(8 * 1024));
      const big = perChar(shape(64 * 1024));
      expect(big, `${small} ms/char at 8 KiB, ${big} at 64 KiB`).toBeLessThan(4 * Math.max(small, 2e-5));
    }, 30_000);
  }
});
