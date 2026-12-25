// No text under 12 px (#1264), read in the sources: quick, and it also sees what no test screen
// shows. The computed sizes are checked in the browser (`e2e/maquette/text-audit.ts`).
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const src = join(import.meta.dirname, '../..');
const files = (readdirSync(src, { recursive: true }) as string[]).filter(
  (f) => /\.(svelte|css|ts)$/.test(f) && !f.includes('__tests__'),
);

/** The value of a declaration that sets a text size, in CSS, a style object or an attribute. */
const DECLARATION = /(?:\bfont-size|\bfontSize|--fs-[\w-]+|(?<![-\w.])font)\s*[:=]\s*(['"`]?)([^;{}'"`\n]+)\1/g;

/** Why a size may draw text under 12 px, or nothing. */
function tooSmall(value: string): string | undefined {
  // Zero draws no text: a way to hide a label.
  if (value.trim() === '0') return;
  // A bare number, as in an SVG attribute or a style object.
  if (/^\d*\.?\d+$/.test(value.trim()) && Number(value) < 12) return value.trim();
  // A floor of 12 px: what is inside may be smaller.
  if (/^max\(\s*(var\(--fs-(micro|meta)\)|12px)\s*,/.test(value.trim())) return;
  for (const [, n, unit] of value.matchAll(/(?<![\w.-])(\d*\.?\d+)(px|pt|rem|em|%)?/g)) {
    const size = Number(n);
    if (unit === 'px' && size < 12) return `${n}px`;
    if (unit === 'pt' && size < 9) return `${n}pt`;
    if (unit === 'rem' && size < 0.75) return `${n}rem`;
    // Smaller than the text around it, which may be 12 px.
    if ((unit === 'em' && size < 1) || (unit === '%' && size < 100)) return `${n}${unit} without a floor`;
  }
  return value.match(/\b(smaller|x-small|xx-small)\b/)?.[0];
}

function smallSizes(source: string): string[] {
  return source.split('\n').flatMap((line, i) =>
    // `sup` and `sub` are smaller by nature.
    /^\s*(sup|sub)\b/.test(line)
      ? []
      : [...line.matchAll(DECLARATION)].flatMap(([, , value]) => {
          const why = tooSmall(value);
          return why ? [`${i + 1}: ${why}`] : [];
        }),
  );
}

describe('text size', () => {
  it('sees the ways a small size is written', () => {
    for (const css of [
      'font-size: 11px;',
      "fontSize: '10.5px',",
      'font: 600 11px/1.4 var(--font);',
      '--fs-micro: 11px;',
      'font-size: var(--fs-micro, 11px);',
      'font-size: 0.86em;',
      'font-size: smaller;',
      '<text font-size="9">',
    ])
      expect(smallSizes(css), css).toHaveLength(1);
    for (const css of [
      'font-size: 12px;',
      'font: 11pt/1.55 sans-serif;',
      'font-size: max(var(--fs-micro), 0.86em);',
      'font-size: var(--fs-meta);',
      'font-family: var(--font);',
      "fontSize: '1.15em',",
      'sup { font-size: 0.75em; }',
      'font-size: 0;',
    ])
      expect(smallSizes(css), css).toEqual([]);
  });

  it('writes no size under 12 px in the interface', () => {
    expect(files.length).toBeGreaterThan(100);
    expect(files.flatMap((f) => smallSizes(readFileSync(join(src, f), 'utf8')).map((s) => `${f}:${s}`))).toEqual([]);
  });
});
