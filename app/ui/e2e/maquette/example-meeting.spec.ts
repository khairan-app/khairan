// The example meeting of the first day (#1317), opened from the start card: keyboard, sources,
// history, accessibility, and nothing about it sent to the fake backend.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

type Mock = {
  invokeNow: (cmd: string, args?: Record<string, unknown>) => unknown;
  callCount: (cmd: string) => number;
  resetCounts: () => void;
};

const main = (page: Page) => page.locator('main');
const card = (page: Page) => main(page).getByRole('region', { name: 'Pour commencer' });
const entry = (page: Page) => card(page).getByRole('button', { name: 'Voir un exemple de réunion', exact: true });
const title = (page: Page) => main(page).getByRole('heading', { level: 1, name: 'Jardin partagé : préparer la journée portes ouvertes' });
const panel = (page: Page) => page.locator('#transcript-panel');
const leave = (page: Page) => main(page).getByRole('button', { name: 'Revenir à l’accueil' });

async function openEmpty(page: Page) {
  await page.goto('/#/today');
  await expect(main(page).getByRole('list', { name: 'La journée' }).locator('> li').first()).toBeVisible();
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    const meetings = mock.invokeNow('list_meetings', { filter: { limit: 5000 } }) as { id: string }[];
    mock.invokeNow('delete_meetings', { ids: meetings.map((m) => m.id) });
    const notes = mock.invokeNow('list_memo_summaries', { filter: { limit: 200 } }) as { memos: { id: number }[] };
    mock.invokeNow('delete_memos', { ids: notes.memos.map((m) => m.id) });
  });
  await expect(entry(page)).toBeVisible();
}

async function openExample(page: Page) {
  await entry(page).focus();
  await page.keyboard.press('Enter');
  await expect(title(page)).toBeVisible();
}

async function accessible(page: Page) {
  // Not over a row: its hover tint is the pointer's, not the page's.
  await page.mouse.move(0, 0);
  await page.addStyleTag({ content: '.shell::before { display: none !important; } * { animation: none !important; transition: none !important; }' });
  const { violations } = await new AxeBuilder({ page }).include('main').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
}

/** Commands that write, or that only a real meeting's page would send. */
const NEVER = [
  'get_meeting', 'get_transcript', 'get_meeting_context', 'get_meeting_audio', 'list_chapters', 'list_extracts', 'list_extract_suggestions', 'list_backlinks',
  'add_note', 'update_note', 'delete_note', 'set_action_status', 'update_action', 'update_decision', 'rename_speaker', 'rename_meeting', 'edit_segment',
  'delete_segment', 'edit_report', 'regenerate_report', 'correlate', 'ask', 'export_meeting', 'save_export', 'set_meeting_project', 'preview_delete_meetings', 'save_settings',
];
const sent = (page: Page) =>
  page.evaluate((names) => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    return names.filter((n) => mock.callCount(n));
  }, NEVER);

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test.describe(`${size.width}×${size.height}`, () => {
    test.use({ viewport: size });
    test.beforeEach(async ({ page }) => {
      await openEmpty(page);
      await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());
      await openExample(page);
    });

    test('the keyboard: the line is read first, then its button, then a source leads to its sentences', async ({ page }) => {
      await expect(main(page).getByText('Exemple inventé')).toBeInViewport();
      await page.keyboard.press('Tab');
      await expect(leave(page)).toBeFocused();
      const source = main(page).locator('#report .src button.sl').first();
      await source.focus();
      await page.keyboard.press('Enter');
      await expect(page).toHaveURL(/#\/today\/example\?tab=transcript&segment=-7&sources=-7(%2C|,)-10$/);
      await expect(panel(page).locator('li.seg.source')).toHaveCount(2);
      await expect(panel(page).locator('li.seg.source').first()).toContainText('De quatorze heures à dix-huit heures');
      await expect(panel(page).locator('li.seg.source').first()).toBeFocused();
      await expect(leave(page)).toBeInViewport();
      await accessible(page);
      await page.keyboard.press('Escape');
      await expect(panel(page)).toHaveCount(0);
      await expect(source).toBeFocused();
      expect(await sent(page)).toEqual([]);
    });

    test('nothing to write with, and nothing about it reaches the backend', async ({ page }) => {
      await expect(main(page).locator('select, input, textarea, [contenteditable="true"]')).toHaveCount(0);
      await expect(main(page).getByRole('button', { name: /Renommer|Supprimer|Régénérer|Vérifier avec le code|Modifier|confidentielle|Exporter|Corriger/ })).toHaveCount(0);
      await main(page).locator('#notes').getByRole('button', { name: /Mes notes/ }).click();
      await main(page).getByRole('button', { name: /voir ce moment/ }).nth(1).click();
      await expect(panel(page).locator('li.seg:focus')).toContainText('Parfait, on garde ces trois-là.');
      await expect(panel(page).getByRole('button', { name: /Renommer|Supprimer|Corriger|Choisir|Exporter/ })).toHaveCount(0);
      await accessible(page);
      await page.getByRole('button', { name: 'Fermer la transcription' }).click();
      await accessible(page);
      expect(await sent(page)).toEqual([]);
    });

    test('leaving goes back to the card, which opens it again; history and reload work', async ({ page }) => {
      await leave(page).focus();
      await page.keyboard.press('Enter');
      await expect(page).toHaveURL(/#\/today$/);
      await expect(entry(page)).toBeFocused();
      await page.goBack();
      await expect(title(page)).toBeVisible();
      await page.goForward();
      await expect(entry(page)).toBeVisible();
      await openExample(page);
      await page.reload();
      await expect(title(page)).toBeVisible();
    });

    // #1253: a meeting over two screens has a row of links to its parts, here at 860×560 only.
    test('the row of links names only the parts the example has', async ({ page }) => {
      const row = main(page).getByRole('navigation', { name: 'Sur cette page' });
      if (size.width > 860) return void (await expect(row).toHaveCount(0));
      await expect(row.getByRole('button')).toHaveText([/Compte rendu/, /Décisions 3/, /Actions 0\/4/, /Questions ouvertes/, /Mes notes 4/]);
      await row.getByRole('button', { name: 'Mes notes 4' }).click();
      await expect(main(page).getByRole('button', { name: /voir ce moment/ }).first()).toBeInViewport();
      await accessible(page);
    });

    test('neither « Récents » nor the command palette ever names it', async ({ page }) => {
      await leave(page).click();
      await expect(page.locator('nav#sidebar')).not.toContainText('Jardin partagé');
      await page.keyboard.press('ControlOrMeta+k');
      await expect(page.getByRole('dialog')).toBeVisible();
      await expect(page.getByRole('dialog')).not.toContainText('Jardin partagé');
    });
  });
}
