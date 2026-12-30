import { globSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

// The texts of the Windows installer's own pages are ours (tauri.windows.conf.json, customLanguageFiles) and take the place of all of
// Tauri's. One that a new version of Tauri asks for would be empty in the window, without a word at the build: the names are read
// in the installed Tauri, whose program holds its own texts.

const ui = join(__dirname, '../../..');

const names = (text: string, language: string) =>
  [...text.matchAll(new RegExp(`LangString (\\w+) \\$\\{LANG_${language}\\} "`, 'g'))].map((m) => m[1]).sort();
const ours = (file: string, language: string) => names(readFileSync(join(ui, '../src-tauri/windows', file), 'utf8'), language);

it('the Windows installer has every text it needs, in both languages', () => {
  const [program] = globSync('node_modules/@tauri-apps/cli-*/*.node', { cwd: ui });
  const needed = names(readFileSync(join(ui, program), 'latin1'), 'ENGLISH');
  expect(needed).toContain('deleteAppData');
  const english = ours('installer-english.nsh', 'ENGLISH');
  expect(english).toEqual(expect.arrayContaining(needed));
  expect(ours('installer-french.nsh', 'FRENCH')).toEqual(english);
});
