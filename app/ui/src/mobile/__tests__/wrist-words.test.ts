// What the watches say (`app/mobile/watch/words/words.json`) beside what the phone says of the same thing.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import phone from '../../lib/i18n/en/mobile';

const watch = JSON.parse(readFileSync(join(__dirname, '../../../../mobile/watch/words/words.json'), 'utf8')) as Record<'fr' | 'en', { words: Record<string, string> }>;

// The phone's own words only: elsewhere in the app the same French says something else (« Enregistrer » a file).
it('is the same English as on the phone, for the same French', () => {
  const both = Object.entries(watch.fr.words).filter(([, french]) => french in phone);
  expect(both.length).toBeGreaterThan(10);
  expect(both.map(([key, french]) => [french, watch.en.words[key]])).toEqual(both.map(([, french]) => [french, (phone as Record<string, string>)[french]]));
});
