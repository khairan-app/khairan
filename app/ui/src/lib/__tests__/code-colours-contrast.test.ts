import { describe, expect, it } from 'vitest';
import { CODE_STYLES } from '../editor/codeBlocks';
import { contrast } from './themeContrast';
import { defaultTokens, everyTheme, parseColour } from './themeTokens';

// WCAG 1.4.3 (contrast, minimum): the colours of code in a note's fenced blocks (#1177) are text,
// so each needs 4.5:1 on the code block's background (`--surface-2`, `.cm-codeblock` in
// livePreview.ts) and on the note's (`--surface`), in every colour theme, light and dark, and 7:1
// (WCAG 1.4.6) in « Contraste élevé », as its other text.

const tokens = [...new Set(CODE_STYLES.map((s) => /^var\(--([\w-]+)\)$/.exec(s.color)?.[1] ?? s.color))];

describe('code colours contrast (WCAG 1.4.3)', () => {
  it('are app.css tokens, set in light and in dark', () => {
    expect(tokens.every((t) => t.startsWith('code-'))).toBe(true);
    for (const scheme of ['light', 'dark'] as const) {
      const def = defaultTokens(scheme);
      expect(tokens.filter((t) => def[t] === undefined), scheme).toEqual([]);
    }
  });

  for (const [theme, t] of everyTheme()) {
    const min = theme.startsWith('contrast ') ? 7 : 4.5;
    it(`${theme}: every code colour reaches ${min}:1 on the code block and on the note`, () => {
      const low: string[] = [];
      for (const token of tokens)
        for (const bg of ['surface-2', 'surface']) {
          const c = contrast(parseColour(t[token])!, parseColour(t[bg])!);
          if (c < min) low.push(`--${token} on --${bg}: ${c.toFixed(2)}`);
        }
      expect(low).toEqual([]);
    });
  }
});
