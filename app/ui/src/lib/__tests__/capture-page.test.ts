// The quick capture window has its own HTML page (#1179): the same document as `index.html`, with
// the same content security policy, around another entry script.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

const UI = join(__dirname, '../../..');
const read = (file: string) => readFileSync(join(UI, file), 'utf8');

it('capture.html differs from index.html by its entry script only', () => {
  expect(read('capture.html')).toBe(read('index.html').replace('/src/main.ts', '/src/capture-main.ts'));
  expect(read('capture.html')).toContain('/src/capture-main.ts');
});
