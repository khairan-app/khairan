// The website's demo (#1663), built as the site serves it (`npm run build:demo`): what a visitor sees, in
// both languages, and what the page promises. Nothing leaves it, nothing stays after it, and it
// never asks for the microphone.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const LANGS = {
  fr: {
    page: '/demo/', today: 'Aujourd’hui', promise: 'Tout est inventé. Rien n’est gardé ni envoyé.',
    steps: ['Un compte rendu', 'Une décision et ses phrases', 'Une action vérifiée dans le code', 'Une note qui cite la réunion'],
    meeting: 'Daily CYGNE', decision: 'Le script de migration des stations avance par pages de 500, avec une reprise sur erreur.',
    said: 'On garde les pages de 500 et on ajoute une reprise sur erreur.', check: 'Fusionné ce matin (MR !482)',
    note: 'Idées pour la reprise sur erreur', noteBody: 'Texte de la note', typed: 'Demander à Karim pour la recette.', later: 'Avant la mise en production',
    listen: 'Démarrer l’écoute', noListening: 'La démo n’écoute rien et ne demande jamais le micro', install: 'Installer Khairan', other: 'English',
    live: 'En direct', settings: 'Réglages', small: 'Cette démo demande un écran plus large', anyway: 'L’ouvrir quand même',
  },
  en: {
    page: '/en/demo/', today: 'Today', promise: 'Everything is made up. Nothing is kept or sent.',
    steps: ['A summary', 'A decision and its sentences', 'An action checked in the code', 'A note citing the meeting'],
    meeting: 'CYGNE daily', decision: 'The script that migrates the stations works in pages of 500, with a retry on errors.',
    said: 'Let’s go with pages of 500 and add a retry on errors.', check: 'Merged this morning (MR !482)',
    note: 'Ideas for the retry on errors', noteBody: 'Note text', typed: 'Ask Karim about staging.', later: 'Before the production release',
    listen: 'Start listening', noListening: 'The demo listens to nothing and never asks for your microphone', install: 'Install Khairan', other: 'Français',
    live: 'Live', settings: 'Settings', small: 'This demo needs a wider screen', anyway: 'Open it anyway',
  },
} as const;

/** What must stay empty while the page is used; `refused`: the commands it asked for in vain (`src/demo/backend.ts`). */
type Watched = { elsewhere: string[]; errors: string[]; refused: string[] };

async function open(page: Page, address: string): Promise<Watched> {
  const seen: Watched = { elsewhere: [], errors: [], refused: [] };
  const own = new URL(test.info().project.use.baseURL!).origin;
  page.on('request', (r) => {
    const url = r.url();
    // Its own files only: neither the website's other pages, nor anyone else.
    if (!/^(data|blob):/.test(url) && !(url.startsWith(`${own}/demo/`) || url.startsWith(`${own}/en/demo/`))) seen.elsewhere.push(url);
  });
  page.on('pageerror', (e) => {
    // Chromium's word for a screen left before it had finished to fade in.
    if (!/^Transition was skipped/.test(e.message)) seen.errors.push(e.message);
  });
  page.on('console', (m) => {
    if (m.type() === 'error') seen.errors.push(m.text());
    const refused = /^\[demo\] refused: (\w+)/.exec(m.text());
    if (refused) seen.refused.push(refused[1]);
  });
  await page.addInitScript(() => {
    const asked: string[] = [];
    Object.assign(window, { __asked: asked });
    const media = navigator.mediaDevices;
    if (media) media.getUserMedia = () => (asked.push('microphone'), Promise.reject(new Error('asked')));
    const permission = window.Notification;
    if (permission) permission.requestPermission = () => (asked.push('notifications'), Promise.resolve('denied' as const));
  });
  await page.goto(address);
  return seen;
}

async function promisesKept(page: Page, seen: Watched, refused: string[] = []) {
  expect.soft(seen).toEqual({ elsewhere: [], errors: [], refused });
  expect.soft(await page.evaluate(() => (window as unknown as { __asked: string[] }).__asked)).toEqual([]);
  expect.soft(await page.evaluate(async () => (await indexedDB.databases()).length)).toBe(0);
  expect(await page.context().storageState()).toEqual({ cookies: [], origins: [] });
}

/** The bar above the interface. */
const bar = (page: Page) => page.getByRole('complementary', { name: /À propos de cette démo|About this demo/ });

for (const lang of ['fr', 'en'] as const) {
  const w = LANGS[lang];
  const step = (page: Page, n: number) => bar(page).getByRole('link', { name: w.steps[n], exact: true });
  const main = (page: Page) => page.getByRole('main');

  test.describe(`the demo (${lang})`, () => {
    test('goes from a summary to the sentences of its decision, to the code, to a note one writes in', async ({ page }) => {
      const seen = await open(page, w.page);
      await expect(main(page).getByRole('heading', { name: w.today, level: 1 })).toBeVisible();
      await expect(page.locator('html')).toHaveAttribute('lang', lang);
      await expect(bar(page)).toContainText(w.promise);

      await step(page, 0).click();
      await expect(main(page).getByRole('heading', { name: w.meeting })).toBeVisible();
      await expect(main(page)).toContainText(w.decision);

      await step(page, 1).click();
      await expect(main(page).getByText(w.said)).toBeInViewport();

      await step(page, 2).click();
      await expect(main(page)).toContainText(w.check);

      await step(page, 3).click();
      const note = main(page).getByRole('textbox', { name: w.noteBody });
      await expect(note).toContainText(w.decision);
      await note.click();
      await page.keyboard.press('ControlOrMeta+End');
      await page.keyboard.type(w.typed);
      // Another note, then back: what was typed is there, in the memory of the page.
      await main(page).getByRole('link', { name: w.later }).click();
      await expect(note).not.toContainText(w.typed);
      await step(page, 3).click();
      await expect(note).toContainText(w.typed);

      await promisesKept(page, seen);
      await page.reload();
      await expect(note).toContainText(w.decision);
      await expect(note).not.toContainText(w.typed);
    });

    test('says what it does not do', async ({ page }) => {
      const seen = await open(page, w.page);
      await page.getByRole('button', { name: w.listen }).click();
      await expect(page.getByText(w.noListening)).toBeVisible();
      for (const [screen, title] of [['live', w.live], ['settings', w.settings]]) {
        await page.goto(`${w.page}#/${screen}`);
        await expect(main(page).getByRole('heading', { name: title, level: 1 })).toBeVisible();
        await expect(main(page).getByRole('link', { name: w.install })).toHaveAttribute('href', '../#install');
      }
      await promisesKept(page, seen, ['start_meeting']);
    });

    test('shows every screen without a failure, all in one language', async ({ page }) => {
      const seen = await open(page, w.page);
      await expect(main(page).getByRole('heading', { name: w.today, level: 1 })).toBeVisible();
      const meetings = ['daily-cygne', 'sprint-cygne', 'export-brindille', 'huddle-flotte', 'point-brindille', 'tete-a-tete'];
      const screens = [
        'today', 'notes', ...[1, 2, 3, 4, 5, 6].map((n) => `notes/${n}`), 'notes/trash', 'meetings', ...meetings.map((m) => `meetings/${m}`), 'meetings/daily-cygne?tab=transcript',
        'meetings/trash', 'projects', ...['', '?tab=meetings', '?tab=notes', '?tab=actions', '?tab=context'].map((tab) => `projects/1${tab}`), 'projects/2', 'actions', 'search', 'people/Karim', 'live', 'settings',
      ];
      const french = /[àâçèéêîôùûœ«»]|\b(les|des|une|avec|pour|dans|sur|aucune?|réunions?)\b/i;
      for (const screen of screens) {
        await page.goto(`${w.page}#/${screen}`);
        await page.waitForTimeout(250);
        if (lang === 'en') expect.soft(french.exec(await page.locator('#app').innerText())?.[0], screen).toBeUndefined();
      }
      await promisesKept(page, seen);
    });

    test('opens the same screen in the other language', async ({ page }) => {
      await open(page, `${w.page}#/projects/1`);
      const other = LANGS[lang === 'fr' ? 'en' : 'fr'];
      await expect(main(page).getByRole('heading', { name: 'CYGNE', exact: true })).toBeVisible();
      await page.getByRole('link', { name: w.other }).click();
      await expect(page).toHaveURL(new RegExp(`${other.page}#/projects/1$`));
      await expect(bar(page)).toContainText(other.promise);
    });

    for (const colorScheme of ['light', 'dark'] as const) {
      test(`can be read and reached by everyone, ${colorScheme}`, async ({ page }) => {
        await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
        for (const screen of ['today', 'live', 'settings']) {
          await page.goto(`${w.page}#/${screen}`);
          await expect(main(page).getByRole('heading', { level: 1 })).toBeVisible();
          const { violations } = await new AxeBuilder({ page }).include('#demo-bar').include('main').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
          expect.soft(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`), screen).toEqual([]);
        }
      });
    }

    test.describe('on a phone', () => {
      test.use({ viewport: { width: 390, height: 844 } });

      test('says that it needs a wider screen, and loads nothing of the interface until asked', async ({ page }) => {
        const loaded: string[] = [];
        page.on('request', (r) => loaded.push(r.url()));
        await page.goto(w.page);
        await expect(page.getByRole('heading', { name: w.small })).toBeVisible();
        // Without the website's film beside it, none is shown.
        await expect(page.locator('video')).toHaveCount(0);
        expect(loaded.filter((u) => /\/open-/.test(u))).toEqual([]);
        await page.getByRole('button', { name: w.anyway }).click();
        await expect(page.getByRole('main').getByRole('heading', { name: w.today, level: 1 })).toBeVisible();
      });
    });
  });
}

// The interface asks for a calendar to be added on Windows and Linux; the demo's meetings are there all the same (#1724, #1756).
for (const [platform, system] of [['windows', 'Windows NT 10.0; Win64; x64'], ['linux', 'X11; Linux x86_64']] as const) {
  test.describe(`the demo for a visitor on ${platform}`, () => {
    test.use({ userAgent: `Mozilla/5.0 (${system}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36` });

    test('shows its coming meetings', async ({ page }) => {
      const seen = await open(page, '/demo/#/meetings');
      await expect(page.locator('html')).toHaveAttribute('data-platform', platform);
      const main = page.getByRole('main');
      await expect(main.getByRole('button', { name: 'Préparer' }).first()).toBeVisible();
      await expect(main.getByRole('button', { name: 'Afficher les réunions de mon calendrier' })).toHaveCount(0);
      await promisesKept(page, seen);
    });
  });
}
