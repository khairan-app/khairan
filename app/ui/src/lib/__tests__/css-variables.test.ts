import { globSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

// A colour that names a variable that does not exist is silently ignored: « Supprimer
// définitivement » and the « Supprimer » of the menus were not red for that reason.
it('every CSS variable used without a fallback is defined somewhere', () => {
  const text = globSync('src/**/*.{svelte,css,ts}')
    .filter((file) => !file.includes('__tests__'))
    .map((file) => ({ file, text: readFileSync(file, 'utf8') }));
  // `--x: …` in a style sheet, `style:--x={…}` in a component, `'--x', …` set by a script.
  const defined = new Set(text.flatMap((f) => [...f.text.matchAll(/(?<!var\()(--[a-z][a-z0-9-]*)['"`]?\s*[:=,]/g)].map((m) => m[1])));
  const unknown = text.flatMap((f) =>
    [...f.text.matchAll(/var\((--[a-z][a-z0-9-]*)\)/g)].filter((m) => !defined.has(m[1])).map((m) => `${f.file}: ${m[1]}`),
  );
  expect(unknown).toEqual([]);
});
