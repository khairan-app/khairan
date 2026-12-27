// The privacy policy that the app opens is a page of this repository, in the language of the app.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import { privacyPolicy } from '../policy';

test.each([
  ['fr', '# Politique de confidentialité de Khairan'],
  ['en', '# Khairan privacy policy'],
] as const)('the policy in %s is there', (lang, title) => {
  const [site, file] = privacyPolicy(lang).split('/blob/main/');
  expect(site).toBe('https://github.com/khairan-app/khairan');
  expect(readFileSync(join(__dirname, '../../../../..', file), 'utf8').split('\n')).toContain(title);
});
