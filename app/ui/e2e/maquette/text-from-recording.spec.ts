// A meeting stopped before its transcription model was there: Khairan writes its text from its recording, and the page of the
// meeting says so, against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

type Here = { text: 'waiting' | 'writing' | 'failed' | 'written'; error?: string; status?: 'ended' | 'done'; sentences?: number };
type Mock = { __stenoMock: { recorder(o: { here: unknown }): void } };

const WHY = 'modèle de transcription indisponible : réseau injoignable';
/** As long as a real one may be, with an address that has no space to break at. */
const LONG_WHY =
  'modèle de transcription indisponible : https://exemple.test/modeles/transcription/multilingue/version-3/encodeur-int8-du-modele.onnx est injoignable (connexion refusée par le pare-feu de votre réseau)';

const summary = (page: Page) => page.locator('#report');
const transcript = (page: Page) => page.getByRole('complementary', { name: 'Transcription' });
const heading = (page: Page, name: string) => summary(page).getByRole('heading', { name, exact: true });

/** Where the text of this meeting is, as the core says it, with no more than `sentences` of it there already. */
async function stands(page: Page, id: string, { status = 'ended', error, text, sentences }: Here) {
  await page.evaluate(
    (here) => (window as unknown as Mock).__stenoMock.recorder({ here }),
    { id, status, text, error: error ?? null, cut_at_s: null, no_space: false, no_voices: false, sentences },
  );
}

/** A meeting stopped at once, without a word of it written, whose text stands so: its page, and its id. */
async function stoppedAtOnce(page: Page, here: Here, answer = /^(Plus tard|Later)$/): Promise<string> {
  await page.goto('/#/live');
  const main = page.locator('main.content');
  await main.getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }).click();
  await main.getByRole('button', { name: /^(Arrêter l’écoute|Stop listening)$/ }).click();
  await expect(page).toHaveURL(/#\/meetings\/.+/);
  const id = decodeURIComponent(new URL(page.url()).hash.split('/')[2]);
  // On a slow machine, the fake call may have said something meanwhile.
  await stands(page, id, { ...here, sentences: 0 });
  await page.getByRole('dialog').getByRole('button', { name: answer }).click();
  return id;
}

/** What the page says above the summary, and above the sentences, of the part of the text that is not there yet. */
const missingPart = (page: Page) => [summary(page), transcript(page)].map((place) => place.locator('.notice'));
/** A meeting with a summary and sentences, whose text stands so: a part of it is still to come. */
async function partThere(page: Page, here: Here) {
  await page.goto('/#/meetings/daily-cygne?tab=transcript');
  await expect(transcript(page).locator('[data-segment]').first()).toBeVisible();
  await stands(page, 'daily-cygne', here);
}

test('while its text is written, the page says so in the place of the summary and of the transcript', async ({ page }) => {
  const id = await stoppedAtOnce(page, { text: 'waiting' });
  await expect(heading(page, 'La transcription est en cours d’écriture')).toBeVisible();
  await stands(page, id, { text: 'writing' });
  await expect(heading(page, 'La transcription est en cours d’écriture')).toBeVisible();
  // Without a word to summarise yet.
  await expect(summary(page).getByRole('button', { name: 'Générer le compte rendu', exact: true })).toHaveCount(0);

  await page.locator('main.content').getByRole('button', { name: 'Transcription', exact: true }).click();
  await expect(transcript(page).getByRole('heading', { name: 'La transcription est en cours d’écriture', exact: true })).toBeVisible();
  await expect(transcript(page).getByText('Aucune phrase transcrite.')).toHaveCount(0);

  await stands(page, id, { text: 'written', status: 'done' });
  await expect(heading(page, 'Pas encore de compte rendu')).toBeVisible();
  await expect(summary(page).getByRole('button', { name: 'Générer le compte rendu', exact: true })).toBeVisible();
  await expect(transcript(page).getByRole('heading', { name: 'La transcription est en cours d’écriture', exact: true })).toHaveCount(0);
});

test('without its model, the page says why, and « Réessayer maintenant » writes the text', async ({ page }) => {
  await stoppedAtOnce(page, { text: 'waiting', error: WHY });
  await expect(heading(page, 'La transcription n’a pas encore pu être écrite')).toBeVisible();
  await expect(summary(page).getByText('Modèle de transcription indisponible : réseau injoignable.', { exact: true })).toBeVisible();
  await page.locator('main.content').getByRole('button', { name: 'Transcription', exact: true }).click();
  await summary(page).getByRole('button', { name: 'Réessayer maintenant', exact: true }).click();
  await expect(heading(page, 'La transcription est en cours d’écriture')).toBeVisible();
  await expect(transcript(page).locator('[data-segment]').first()).toBeVisible({ timeout: 10_000 });
  await expect(heading(page, 'Pas encore de compte rendu')).toBeVisible();
});

test('a text that could not be written says why, and is written again on request', async ({ page }) => {
  await stoppedAtOnce(page, { text: 'failed', error: WHY, status: 'done' });
  await expect(heading(page, 'La transcription n’a pas pu être écrite')).toBeVisible();
  await expect(summary(page).getByText('Modèle de transcription indisponible : réseau injoignable.', { exact: true })).toBeVisible();
  await summary(page).getByRole('button', { name: 'Réessayer', exact: true }).click();
  await expect(heading(page, 'La transcription est en cours d’écriture')).toBeVisible();
});

test('the summary asked for at the stop comes after the text', async ({ page }) => {
  const id = await stoppedAtOnce(page, { text: 'waiting' }, /^Rédiger maintenant$/);
  await expect(heading(page, 'La transcription est en cours d’écriture')).toBeVisible();
  await expect(summary(page).getByText('Le compte rendu sera rédigé ensuite.', { exact: true })).toBeVisible();
  await stands(page, id, { text: 'written', status: 'done' });
  await expect(page.locator('article.report')).toBeVisible({ timeout: 10_000 });
});

test('while another meeting is listened to, the text is said to come after it', async ({ page }) => {
  const id = await stoppedAtOnce(page, { text: 'waiting' });
  await page.evaluate(() => (location.hash = '#/live'));
  await page.locator('main.content').getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(page.locator('main.content').getByRole('button', { name: 'Arrêter l’écoute' })).toBeVisible();
  await page.evaluate((id) => (location.hash = `#/meetings/${id}`), id);
  await expect(heading(page, 'La transcription n’est pas encore écrite')).toBeVisible();
});

test('when only a part of the text is there, the summary and the transcript say that the rest is to come', async ({ page }) => {
  await partThere(page, { text: 'writing' });
  for (const notice of missingPart(page)) await expect(notice).toContainText('Une partie de la transcription est en cours d’écriture');
  await expect(page.locator('article.report')).toBeVisible();
  await expect(transcript(page).locator('[data-segment]').first()).toBeVisible();

  await stands(page, 'daily-cygne', { text: 'waiting', error: WHY });
  for (const notice of missingPart(page)) {
    await expect(notice).toContainText('Une partie de la transcription n’a pas encore pu être écrite');
    await expect(notice).toContainText('Modèle de transcription indisponible : réseau injoignable.');
  }
  await transcript(page).getByRole('button', { name: 'Réessayer maintenant', exact: true }).click();
  for (const notice of missingPart(page)) await expect(notice).toHaveCount(0, { timeout: 10_000 });
  await expect(page.locator('article.report')).toBeVisible();
});

test('a part that could not be written is written again on request', async ({ page }) => {
  await partThere(page, { text: 'failed', error: WHY, status: 'done' });
  for (const notice of missingPart(page)) await expect(notice).toContainText('Une partie de la transcription n’a pas pu être écrite');
  await summary(page).getByRole('button', { name: 'Réessayer', exact: true }).click();
  for (const notice of missingPart(page)) await expect(notice).toHaveCount(0, { timeout: 10_000 });
});

// Once, though both the summary and the transcript show it: by the one that can be reached. The button is not a part of what is said.
for (const { width, covered } of [{ width: 1440, covered: false }, { width: 1100, covered: true }]) {
  test(`in a window ${width} wide, a screen reader says once where the text stands when it changes`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const id = await stoppedAtOnce(page, { text: 'waiting' });
    await page.locator('main.content').getByRole('button', { name: 'Transcription', exact: true }).click();
    const told = (covered ? transcript(page) : summary(page)).getByRole('status').filter({ hasText: 'transcription' });
    await expect(told).toContainText('La transcription est en cours d’écriture');
    await expect(page.locator('main.content [inert]').filter({ has: summary(page) })).toHaveCount(covered ? 1 : 0);
    if (!covered) await expect(transcript(page).getByRole('status').filter({ hasText: 'transcription' })).toHaveCount(0);
    await stands(page, id, { text: 'waiting', error: WHY });
    await expect(told).toContainText('La transcription n’a pas encore pu être écrite');
    await expect(told).toContainText('Modèle de transcription indisponible : réseau injoignable.');
    await expect(told).not.toContainText('Réessayer maintenant');

    await stands(page, 'daily-cygne', { text: 'writing' });
    await page.evaluate(() => (location.hash = '#/meetings/daily-cygne?tab=transcript'));
    await expect(told).toContainText('Une partie de la transcription est en cours d’écriture');
    if (!covered) await expect(transcript(page).getByRole('status').filter({ hasText: 'transcription' })).toHaveCount(0);
  });
}

for (const { lang, title, partly, again } of [
  { lang: 'fr', title: 'La transcription n’a pas encore pu être écrite', partly: 'Une partie de la transcription n’a pas encore pu être écrite', again: 'Réessayer maintenant' },
  { lang: 'en', title: 'The transcript could not be written yet', partly: 'Part of the transcript could not be written yet', again: 'Try again now' },
]) {
  for (const viewport of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
    test(`${lang}, ${viewport.width}×${viewport.height}: a long reason stays inside the page and inside the transcript`, async ({ page }) => {
      await page.setViewportSize(viewport);
      if (lang === 'en') {
        await page.goto('/#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        await expect(page.locator('html')).toHaveAttribute('lang', 'en');
      }
      await stoppedAtOnce(page, { text: 'waiting', error: LONG_WHY });
      const inside = async (box: ReturnType<Page['locator']>, says = title) => {
        await expect(box.getByText(says, { exact: true })).toBeVisible();
        const area = (await box.boundingBox())!;
        for (const part of [...(await box.locator('h3, p').all()), box.getByRole('button', { name: again, exact: true })]) {
          const b = (await part.boundingBox())!;
          expect(b.x).toBeGreaterThanOrEqual(area.x);
          expect(b.x + b.width).toBeLessThanOrEqual(area.x + area.width);
        }
        expect(await box.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
      };
      await inside(summary(page).locator('.empty'));
      await page.locator('main.content').getByRole('button', { name: lang === 'fr' ? 'Transcription' : 'Transcript', exact: true }).click();
      await inside(page.locator('main.content aside .empty'));
      await stands(page, 'daily-cygne', { text: 'waiting', error: LONG_WHY });
      await page.evaluate(() => (location.hash = '#/meetings/daily-cygne?tab=transcript'));
      await inside(summary(page).locator('.notice'), partly);
      await inside(page.locator('main.content aside .notice'), partly);
    });
  }
}
