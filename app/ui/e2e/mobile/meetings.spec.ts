import { expect, test, type Locator, type Page } from '@playwright/test';
import { call, emit, longPress, openPhone, sheet, shown, slide, tab } from './phone';

test('a meeting is read, and its transcript opened at the passage of a decision', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: /^09:30\s+Daily CYGNE/ }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Daily CYGNE' })).toBeVisible();
  await expect(shown(page)).toContainText('En bref');
  await shown(page).getByRole('button', { name: 'Voir dans la transcription' }).first().tap();
  await expect(sheet(page).getByRole('heading', { name: 'Transcription' })).toBeVisible();
  await expect(sheet(page).locator('[data-segment].hit').first()).toBeInViewport();
});

test('a sentence corrected on the computer changes in the transcript being read', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: /^09:30\s+Daily CYGNE/ }).tap();
  await shown(page).locator('[data-transcript]').tap();
  const line = sheet(page).locator('[data-segment]').first();
  const id = Number(await line.getAttribute('data-segment'));
  await call(page, 'edit_segment', { id, text: 'Une phrase corrigée ailleurs.' });
  await expect(line).not.toContainText('corrigée ailleurs');
  await emit(page, 'steno://transcript', { meeting_id: 'another' });
  await emit(page, 'steno://transcript', { meeting_id: 'daily-cygne' });
  await expect(line).toContainText('Une phrase corrigée ailleurs.');
});

test('a meeting slid to the left goes to the trash, and comes back', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  const line = shown(page).locator('.ln').filter({ hasText: 'Daily CYGNE' }).first();
  await slide(page, line, 'left');
  await expect(shown(page).locator('.ln [data-meeting="daily-cygne"]')).toHaveCount(0);
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).locator('.ln [data-meeting="daily-cygne"]')).toBeVisible();
  // A meeting has nothing on the other side: the line does not move.
  await slide(page, shown(page).locator('.ln').first(), 'right');
  await expect(shown(page).locator('.ln').first()).not.toHaveAttribute('data-to');
});

test('the menu of a meeting is the same from its line and from its page', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await longPress(page, shown(page).locator('.ln [data-meeting="daily-cygne"]'));
  const held = await sheet(page).locator('.rw b').allTextContents();
  expect(held).toEqual(['Partager le compte rendu', 'Copier', 'Renommer', 'Projet', 'Étiquettes…', 'Confidentielle', 'Supprimer']);
  await sheet(page).getByRole('button', { name: 'Renommer' }).tap();
  await sheet(page).getByRole('textbox').fill('Daily du jeudi');
  await page.keyboard.press('Enter');
  await expect(shown(page).locator('.ln [data-meeting="daily-cygne"]')).toContainText('Daily du jeudi');
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  await shown(page).getByRole('button', { name: 'Actions de la réunion' }).tap();
  expect(await sheet(page).locator('.rw b').allTextContents()).toEqual(held);
});

/** In a browser, the paper of a PDF opens in a window of its own: kept here instead. */
async function keepPaper(page: Page): Promise<() => Promise<string>> {
  await page.evaluate(() => {
    window.open = (url) => ((window as { paper?: string }).paper = String(url), null);
  });
  return () => page.evaluate(async () => ((window as { paper?: string }).paper ? (await fetch((window as { paper?: string }).paper!)).text() : ''));
}

test('a summary is shared as text or as a PDF', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  const paper = await keepPaper(page);
  const share = shown(page).getByRole('button', { name: 'Partager le compte rendu' });

  await share.tap();
  await sheet(page).getByRole('radio', { name: 'Texte' }).tap();
  await expect(page.getByText('Compte rendu copié.')).toBeVisible();
  // The title of the meeting and the whole date, once: the summary's own title is left out.
  expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(/^Daily CYGNE · 26 novembre 2026 à 09:30\n\nEn bref\n/);
  expect(await paper()).toBe('');

  await share.tap();
  await sheet(page).getByRole('radio', { name: 'PDF' }).tap();
  await expect.poll(paper).toContain('<h1>Daily CYGNE</h1><p><em>26 novembre 2026 à 09:30</em></p><h2>En bref</h2>');
  // A page that asks for nothing outside.
  expect(await paper()).toContain("default-src 'none'");
});

test('the summary of a confidential meeting is shared after a warning only', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  const paper = await keepPaper(page);
  await shown(page).getByRole('button', { name: 'Actions de la réunion' }).tap();
  await sheet(page).getByRole('switch', { name: /Confidentielle/ }).tap();
  await sheet(page).getByRole('button', { name: 'Marquer confidentielle' }).tap();
  await expect(shown(page).getByText('Confidentielle', { exact: true })).toBeVisible();

  await shown(page).getByRole('button', { name: 'Partager le compte rendu' }).tap();
  await sheet(page).getByRole('radio', { name: 'PDF' }).tap();
  await expect(sheet(page)).toContainText('Partagé, son compte rendu quitte ce téléphone.');
  expect(await paper()).toBe('');
  await sheet(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(sheet(page)).toHaveCount(0);
  expect(await paper()).toBe('');
});

test('a project shows its meetings only, and what is coming leaves', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await expect(shown(page).getByRole('heading', { name: 'À venir' })).toBeVisible();
  await shown(page).getByRole('group', { name: 'Filtrer les réunions' }).getByRole('button', { name: 'Brindille' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'À venir' })).toHaveCount(0);
  await expect(shown(page).locator('.ln').filter({ hasNotText: 'Brindille' })).toHaveCount(0);
  await expect(shown(page).locator('.ln').first()).toBeVisible();
});

type Mock = { slow: (cmd: string, ms: number) => void; fail: (cmd: string) => void };

test('what is coming has its place before the list is drawn: no line moves under a finger', async ({ page }) => {
  await openPhone(page);
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.slow('upcoming', 1000));
  await tab(page, 'meetings').tap();
  const line = shown(page).locator('.lst .ln').filter({ hasText: 'Daily CYGNE' });
  await line.waitFor();
  const drawn = await line.boundingBox();
  await expect(shown(page).getByRole('heading', { name: 'À venir' })).toBeVisible();
  expect(await line.boundingBox()).toEqual(drawn);
});

test('what is coming cannot be read: the list is there all the same', async ({ page }) => {
  await openPhone(page);
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.fail('upcoming'));
  await tab(page, 'meetings').tap();
  await expect(shown(page).locator('.lst .ln').filter({ hasText: 'Daily CYGNE' })).toBeVisible();
  await expect(shown(page).getByRole('heading', { name: 'À venir' })).toHaveCount(0);
});

test('with many projects, « Réunions » has one chip for them all', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  for (let i = 1; i <= 18; i++) await call(page, 'create_project', { name: `Chantier ${i}` });
  const chips = shown(page).getByRole('group', { name: 'Filtrer les réunions' });
  await expect(chips.getByRole('button').nth(1)).toHaveText('Projets');
  await chips.getByRole('button', { name: 'Projets' }).tap();
  await expect(sheet(page).getByRole('radio', { checked: true })).toHaveText('Tous les projets');
  await sheet(page).getByRole('radio', { name: 'Brindille' }).tap();
  await expect(chips.getByRole('button').nth(1)).toHaveText('Brindille');
  await expect(shown(page).locator('.ln').filter({ hasNotText: 'Brindille' })).toHaveCount(0);
  await expect(shown(page).locator('.ln').first()).toBeVisible();
  // Only what holds meetings is offered among the tags.
  await chips.getByRole('button', { name: 'Brindille' }).tap();
  await sheet(page).getByRole('radio', { name: 'Tous les projets' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'À venir' })).toBeVisible();
});

test('an action is ticked where it is, and « Annuler » opens it again', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'actions').tap();
  const box = shown(page).getByRole('checkbox').first();
  const id = Number(await box.getAttribute('data-action'));
  const same = shown(page).locator(`[data-action="${id}"]`);
  await box.tap();
  await expect(same).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(same).toHaveAttribute('aria-checked', 'false');
});

test('an action is given to someone else, for another day', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'actions').tap();
  const line = shown(page).locator('.act').first();
  const id = Number(await line.getByRole('checkbox').getAttribute('data-action'));
  await line.locator('.main').tap();
  await sheet(page).getByLabel('Texte de l’action').fill('Relire la reprise');
  await sheet(page).getByRole('button', { name: 'Demain' }).tap();
  await expect(sheet(page).getByRole('button', { name: /Échéance/ })).toContainText('Vendredi 27 novembre');
  await sheet(page).getByRole('button', { name: 'Enregistrer' }).tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const all = await call<{ id: number; text: string; due: string | null }[]>(page, 'list_actions', { filter: {} });
  expect(all.find((a) => a.id === id)).toMatchObject({ text: 'Relire la reprise', due: '2026-11-27' });
  await expect(shown(page)).toContainText('Relire la reprise');
});

test('the search answers as it is typed, for one kind or for all', async ({ page }) => {
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Rechercher' }).tap();
  const field = shown(page).getByRole('searchbox');
  await expect(field).toBeFocused();
  await field.pressSequentially('export');
  await page.clock.runFor(400);
  await expect(shown(page).locator('mark').first()).toHaveText('export');
  await shown(page).getByRole('group', { name: 'Où chercher' }).getByRole('button', { name: /^Actions/ }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Réunions' })).toHaveCount(0);
  await expect(shown(page).locator('.act').first()).toBeVisible();
  await field.fill('zzz');
  await page.clock.runFor(400);
  await expect(shown(page)).toContainText('Aucun résultat pour « zzz ».');
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
});

test('a meeting is found by its title, and opens', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).getByRole('button', { name: 'Rechercher dans les réunions' }).tap();
  await shown(page).getByRole('searchbox').fill('huddle equipe');
  await page.clock.runFor(400);
  const found = shown(page).locator('.lst .ln');
  await expect(found).toHaveCount(1);
  await expect(found.locator('mark')).toHaveText(['Huddle', 'equipe']);
  await found.tap();
  await expect(shown(page).getByRole('heading', { name: 'Huddle #equipe-flotte' })).toBeVisible();
});

test('each speaker has a colour, the same in the chips and in the words, and « Moi » comes first', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln').first().tap();
  await shown(page).getByRole('button', { name: 'Transcription', exact: true }).tap();
  const ink = (l: Locator) => l.evaluate((e) => getComputedStyle(e).color);
  const chips = sheet(page).locator('.who');
  await expect(chips.first()).toContainText('Moi');
  const seen = new Set<string>();
  for (const chip of await chips.all()) {
    const name = (await chip.innerText()).split('\n').pop()!.trim();
    const colour = await ink(chip.locator('.av'));
    expect(await ink(sheet(page).locator('.said', { hasText: name }).first().locator('.av'))).toBe(colour);
    seen.add(colour);
  }
  expect(seen.size).toBeGreaterThan(2);
});

test('an action of a meeting is shown under the name given to its speaker', async ({ page }) => {
  await openPhone(page);
  await call(page, 'rename_speaker', { meetingId: 'daily-cygne', label: 'Eux-2', displayName: 'Thomas' });
  await shown(page).getByRole('button', { name: /^09:30\s+Daily CYGNE/ }).tap();
  const action = shown(page).locator('.act', { hasText: 'Mettre à jour APP-1251' });
  await expect(action.locator('small')).toContainText('Thomas');
  await action.locator('.main').tap();
  await expect(sheet(page).getByRole('button', { name: /^Pour/ })).toContainText('Thomas');
});
