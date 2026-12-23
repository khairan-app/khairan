import { defineConfig } from 'vitest/config';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { globSync, readFileSync } from 'node:fs';

// Dates déterministes : les libellés (« Aujourd'hui », heures) dépendent du fuseau.
process.env.TZ = 'Europe/Paris';

const ALL = 'src/**/*.test.ts';
// Speed tests: a file that times with the clock shares the computer with no other test file. Other
// tests running beside it would be timed too, and it would fail for a reason that has nothing to do
// with the change. Found by content, so that a new one cannot be forgotten.
const TIMED = globSync(ALL, { cwd: import.meta.dirname })
  .filter((file) => /performance\.now\(|process\.hrtime/.test(readFileSync(`${import.meta.dirname}/${file}`, 'utf8')))
  .map((file) => file.replaceAll('\\', '/'));

export default defineConfig({
  plugins: [svelte()],
  resolve: { conditions: ['browser'] },
  test: {
    environment: 'jsdom',
    // Agent utilisateur de macOS : les textes et valeurs par défaut d'origine (`platform.ts`).
    // Les variantes Linux se testent en passant la plateforme explicitement.
    environmentOptions: {
      jsdom: { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) jsdom' },
    },
    // French interface whatever jsdom's language (`src/test-setup.ts`).
    setupFiles: ['src/test-setup.ts'],
    restoreMocks: true,
    // `vitest run` runs both, one group after the other.
    projects: [
      { extends: true, test: { name: 'unit', include: [ALL], exclude: TIMED, sequence: { groupOrder: 0 } } },
      { extends: true, test: { name: 'speed', include: TIMED, fileParallelism: false, sequence: { groupOrder: 1 } } },
    ],
  },
});
