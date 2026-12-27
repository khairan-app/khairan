// « Licences »: whatever the phone apps hold is there, with the text of its licence.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { byHand } from '../../../licences/byHand.ts';
import { allOf, gathered, packagesOf, page, type Found } from '../../../licences/collect.ts';
import { inWatch, watchLicences } from '../../../licences/watch.ts';
import { paragraphs } from '../licences';

const ui = join(__dirname, '../../..');
const mobile = join(ui, '../mobile');
const words = (text: string) => text.split(/\s+/).filter((w) => w && !/^[-=_*#~]{4,}$/.test(w));
const one = (over: Partial<Found> = {}): Found => ({ name: 'verger', version: '1.0.0', licence: 'MIT', url: 'https://example.org/verger', texts: ['MIT License\n\nCopyright (c) Verger'], ...over });

test('a text goes to the edge of a phone, without losing a word', () => {
  const text = 'MIT License\n\nCopyright (c) 2026 Verger\n\nPermission is hereby granted, free of charge, to any person obtaining\na copy of this software.\n\n  1. The first condition of all those that are listed here, which goes\n     on to the next line.\n  2. The second.';
  expect(paragraphs(text)).toEqual([
    'MIT License',
    'Copyright (c) 2026 Verger',
    'Permission is hereby granted, free of charge, to any person obtaining a copy of this software.',
    '1. The first condition of all those that are listed here, which goes on to the next line.',
    '2. The second.',
  ]);
  for (const own of byHand().flatMap((p) => p.texts)) expect(paragraphs(own).flatMap(words)).toEqual(words(own));
});

describe('what is gathered', () => {
  test('is by name, a text there once however it is laid out, and so is a project with several versions', () => {
    const { projects, texts } = gathered([
      one({ name: 'potager', texts: ['MIT License\r\n\r\nCopyright (c)\r\nVerger\r\n'] }),
      one(),
      one({ version: '2.0.0', texts: ['MIT License\n\nCopyright (c) Verger, 2026'] }),
    ]);
    expect(texts).toEqual(['MIT License\n\nCopyright (c)\nVerger', 'MIT License\n\nCopyright (c) Verger, 2026']);
    expect(projects.map((p) => [p.name, p.version, p.texts])).toEqual([
      ['potager', '1.0.0', [0]],
      ['verger', '1.0.0, 2.0.0', [0, 1]],
    ]);
  });

  test('says a choice of licences in one way', () => {
    const written = (licence: string) => gathered([one({ licence })]).projects[0].licence;
    expect(['MIT/Apache-2.0', 'MIT / Apache-2.0', '(MPL-2.0 OR Apache-2.0)', '(MIT OR Apache-2.0) AND ISC'].map(written)).toEqual([
      'MIT OR Apache-2.0',
      'MIT OR Apache-2.0',
      'MPL-2.0 OR Apache-2.0',
      '(MIT OR Apache-2.0) AND ISC',
    ]);
  });

  test('stops what is built when a project has no licence, or not its text', () => {
    for (const p of [one({ licence: '' }), one({ texts: [] })]) expect(() => gathered([p])).toThrow('The licence of verger is not known');
    expect(gathered([one({ licence: 'Public domain', texts: [] })]).projects).toHaveLength(1);
  });

  test('has the packages of the page, with their own texts', () => {
    const held = packagesOf(['svelte/src/index.js', 'svelte/src/store.js', '@codemirror/view/dist/index.js', 'dompurify/dist/purify.es.mjs'].map((f) => join(ui, 'node_modules', f)));
    expect(held.map((p) => [p.name, p.url])).toEqual([
      ['svelte', 'https://github.com/sveltejs/svelte'],
      ['@codemirror/view', expect.stringMatching(/^https:/)],
      ['dompurify', 'https://github.com/cure53/DOMPurify'],
    ]);
    expect(held[0].texts[0]).toContain('Svelte Contributors');
  });

  test('gives an address that a browser opens', () => {
    for (const at of ['git+https://github.com/a/b.git', 'git://github.com/a/b.git', 'ssh://git@github.com/a/b.git', 'github:a/b', 'a/b', 'https://github.com/a/b'])
      expect(page(at)).toBe('https://github.com/a/b');
  });
});

/** The modules that each Gradle project asks for. */
const asked = Object.fromEntries(
  ['plugin/android', 'gen/android/app', 'watch/wear'].map((app) => {
    const lines = readFileSync(join(mobile, app, 'build.gradle.kts'), 'utf8').split('\n').map((l) => l.trim());
    const modules = lines.filter((l) => /^(implementation|api|runtimeOnly)\(/.test(l) && !/\(project\(/.test(l)).map((l) => /^\w+\("([^"]+)"\)/.exec(l)?.[1] ?? l);
    return [app, modules];
  }),
);

describe('what neither npm nor Cargo lists', () => {
  test.each(Object.entries(asked))('has the libraries of Android: %s', (app, modules) => {
    expect(modules.length).toBeGreaterThan(0);
    const held = app === 'watch/wear' ? inWatch() : byHand();
    expect(modules.filter((m) => !held.some((p) => p.gradle?.some((start) => m.startsWith(start))))).toEqual([]);
  });

  // `UPDATE_LICENCES=1 npx vitest run licences` writes it again.
  test('goes with the app of the watch', () => {
    const file = join(mobile, 'watch/wear/src/main/assets/licences.txt');
    if (process.env.UPDATE_LICENCES) writeFileSync(file, watchLicences());
    expect(existsSync(file) && readFileSync(file, 'utf8').replaceAll('\r', '')).toBe(watchLicences());
  });
});

const cargo = () => {
  try {
    return !!execFileSync('cargo', ['--version']);
  } catch {
    return false;
  }
};
// Once, on Linux and on a Mac: it reads the whole of the workspace.
describe.skipIf(process.platform === 'win32' || (!process.env.CI && !cargo()))('the crates', () => {
  test.each([
    ['aarch64-linux-android', 'Android Jetpack', 'jni'],
    ['aarch64-apple-ios', undefined, 'objc2'],
  ])('all have their licence: %s', { timeout: 240_000 }, (target, library, crate) => {
    const { projects, texts } = allOf('khairan-mobile', target, []);
    const names = projects.map((p) => p.name);
    expect(names).toEqual(expect.arrayContaining(['Khairan', 'ONNX Runtime', 'rusqlite', 'tauri', crate]));
    expect(names.includes('Android Jetpack')).toBe(!!library);
    // Ours, and what only builds the app, are not in it.
    expect(names.filter((n) => /^khairan-|^(cc|serde_derive)$/.test(n))).toEqual([]);
    for (const p of projects) {
      expect(p.url, p.name).toMatch(/^https:\/\/\S+$/);
      if (p.licence !== 'Public domain') expect(p.texts.map((at) => texts[at].length > 200), p.name).toContain(true);
    }
  });
});
