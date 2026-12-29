import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

const SRC = join(__dirname, '../..');
const files = readdirSync(SRC, { recursive: true, encoding: 'utf8' }).map((f) => f.replaceAll('\\', '/'));

// The demo is built from the app (`vite.demo.config.ts`), never the other way round: the app neither carries it
// nor can turn into it.
it('is imported by nothing of the app', () => {
  const app = files.filter((f) => /\.(ts|svelte)$/.test(f) && !f.startsWith('demo/'));
  expect(app.length).toBeGreaterThan(500);
  const reaches = /(?:from|import)\s*\(?\s*['"][./]*(?:src\/)?demo\//;
  expect(reaches.test("import { x } from '../demo/world';")).toBe(true);
  expect(app.filter((f) => reaches.test(readFileSync(join(SRC, f), 'utf8')))).toEqual([]);
});
