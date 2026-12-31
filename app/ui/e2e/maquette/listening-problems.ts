// What the core says when listening has a problem (`capture_notice`, `last_error`), put in the fake backend: made-up and
// long, with a path that has no space to break at, as a system error can give.
import type { Page } from '@playwright/test';

export const NOTICE =
  'Windows ne laisse pas Khairan écouter Microsoft Teams seul : tout ce que joue la même sortie audio est transcrit, notifications et autres apps comprises.';
export const FAILURE =
  'Khairan ne peut pas écouter. Réinstallez Khairan, puis relancez-le (/opt/exemple/khairan/composants/programme-qui-ecoute-la-reunion-introuvable).';

export async function tellProblems(page: Page, live = { capture_notice: NOTICE, last_error: FAILURE }) {
  await page.evaluate(
    (l) => (window as unknown as { __stenoMock: { recorder(o: { live: unknown }): void } }).__stenoMock.recorder({ live: l }),
    live,
  );
}
