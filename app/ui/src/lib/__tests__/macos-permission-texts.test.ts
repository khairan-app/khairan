import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

// The texts of the macOS permission prompts are written three times: Info.plist (the fallback, in
// French) and the InfoPlist.strings of each language. The three have the same keys, the fallback says
// what the French file says, and all of them name the app that asks.

const macos = join(__dirname, '../../../../src-tauri');
const read = (file: string) => readFileSync(join(macos, file), 'utf8');
const strings = (lang: string) => Object.fromEntries([...read(`macos/${lang}.lproj/InfoPlist.strings`).matchAll(/^"(\w+)" = "(.*)";$/gm)].map((m) => [m[1], m[2]]));
const plist = Object.fromEntries([...read('Info.plist').matchAll(/<key>(\w+UsageDescription)<\/key>\s*<string>([^<]*)<\/string>/g)].map((m) => [m[1], m[2]]));

it('the macOS permission prompts say the same thing everywhere, and name Khairan', () => {
  const [fr, en] = [strings('fr'), strings('en')];
  expect(Object.keys(plist)).toContain('NSMicrophoneUsageDescription');
  expect(plist).toEqual(fr);
  expect(Object.keys(en).sort()).toEqual(Object.keys(fr).sort());
  for (const [key, text] of [...Object.entries(fr), ...Object.entries(en)]) expect(text, key).toMatch(/^Khairan /);
});
