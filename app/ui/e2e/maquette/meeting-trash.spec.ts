// The 30-day trash of meetings (#1258), against the fake backend (mock.ts).
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const HUDDLE = 'Huddle #equipe-flotte';
const INCIDENT = 'Point incident ms-pricing';

const list = (page: Page) => page.getByRole('region', { name: 'Liste des réunions' });
const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const trash = (page: Page) => page.locator('[data-meeting-trash]');
const row = (page: Page, name: string) => list(page).getByRole('link', { name: new RegExp(name) });
const trashed = (page: Page, name: string) => trash(page).getByRole('article', { name });
const count = (page: Page) => list(page).locator('[data-meetings-trash-count]');

async function openMeeting(page: Page, name: string) {
  await page.goto('/#/meetings');
  await row(page, name).click();
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(name);
}
const remove = (page: Page) => detail(page).getByRole('button', { name: 'Supprimer la réunion' }).click();
const openTrash = (page: Page) => list(page).getByRole('link', { name: /^Corbeille/ }).click();

test('a meeting goes to the trash without a question, and « Annuler » brings the user back to it', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  const url = page.url();
  await remove(page);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByText('Réunion déplacée dans la corbeille.', { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/#\/meetings$/);
  await expect(row(page, HUDDLE)).toHaveCount(0);
  await expect(count(page)).toHaveText('1');
  await expect(page.getByRole('alert')).toHaveCount(0);

  await page.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(page).toHaveURL(url);
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(HUDDLE);
  await expect(count(page)).toHaveCount(0);
});

test('« Annuler » leaves a user who has moved on where they are', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  await remove(page);
  await row(page, INCIDENT).click();
  await page.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(row(page, HUDDLE)).toBeVisible();
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(INCIDENT);
});

test('delete, open the trash and restore; then delete for good', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  await remove(page);
  await openTrash(page);
  const item = trashed(page, HUDDLE);
  await expect(item).toContainText('Supprimée le');
  await expect(item).toContainText('30 jours restants');
  // Nothing of its content is shown, and nothing leads to it.
  await expect(item.getByRole('link')).toHaveCount(0);
  await item.getByRole('button', { name: 'Restaurer' }).click();
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(HUDDLE);

  await remove(page);
  await openTrash(page);
  await trashed(page, HUDDLE).getByRole('button', { name: 'Supprimer définitivement' }).click();
  const confirm = page.getByRole('dialog', { name: 'Supprimer définitivement cette réunion ?' });
  await expect(confirm).toContainText('la transcription, le compte rendu et l’audio conservé seront effacés et ne pourront pas être récupérés');
  await confirm.getByRole('button', { name: 'Annuler' }).click();
  await expect(trashed(page, HUDDLE)).toBeVisible();
  await trashed(page, HUDDLE).getByRole('button', { name: 'Supprimer définitivement' }).click();
  await confirm.getByRole('button', { name: 'Supprimer définitivement' }).click();
  await expect(trash(page)).toContainText('La corbeille est vide');
});

test('several meetings go to the trash from the selection, then the trash is emptied', async ({ page }) => {
  await page.goto('/#/meetings');
  for (const name of [HUDDLE, INCIDENT]) await list(page).getByRole('checkbox', { name: `Sélectionner « ${name} »`, exact: true }).check();
  await page.getByRole('toolbar', { name: 'Actions sur la sélection' }).getByRole('button', { name: 'Supprimer…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Supprimer 2 réunions ?' });
  await expect(dialog).toContainText('Elles iront dans la corbeille pendant 30 jours');
  await dialog.getByRole('button', { name: 'Supprimer 2 réunions', exact: true }).click();
  await expect(page.getByText('2 réunions déplacées dans la corbeille.', { exact: true })).toBeVisible();
  await expect(count(page)).toHaveText('2');

  await openTrash(page);
  await trash(page).getByRole('button', { name: 'Vider la corbeille' }).click();
  const confirm = page.getByRole('dialog', { name: 'Vider la corbeille ?' });
  await expect(confirm).toContainText('audio conservé');
  await confirm.getByRole('button', { name: 'Vider la corbeille' }).click();
  await expect(trash(page)).toContainText('La corbeille est vide');
  await expect(count(page)).toHaveCount(0);
});

test('a project deleted with its meetings puts them in the trash, restored without a project', async ({ page }) => {
  await page.goto('/#/projects/1');
  await page.getByRole('button', { name: 'Actions du projet' }).click();
  await page.getByRole('menuitem', { name: 'Supprimer le projet et ses réunions' }).click();
  const dialog = page.getByRole('dialog', { name: 'Supprimer le projet et ses réunions ?' });
  await expect(dialog).toContainText('dans la corbeille pendant 30 jours');
  await expect(dialog).toContainText('supprimés définitivement');
  // Nothing to type: the meetings can be taken back.
  await expect(dialog.getByRole('textbox')).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Supprimer le projet' }).click();
  await expect(page.getByText('Projet supprimé.', { exact: true })).toBeVisible();

  await page.goto('/#/meetings/trash');
  await trash(page).getByRole('button', { name: 'Restaurer' }).first().click();
  await expect(page.getByText('Réunion restaurée, sans projet.', { exact: true })).toBeVisible();
});

test('an old address of a trashed meeting says so and offers to restore it', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  const url = page.url();
  await remove(page);
  await expect(page).toHaveURL(/#\/meetings$/);
  await page.goto(url);
  await expect(detail(page).getByRole('heading', { name: 'Cette réunion est dans la corbeille' })).toBeVisible();
  await expect(detail(page).getByRole('link', { name: 'Ouvrir la corbeille' })).toBeVisible();
  await detail(page).getByRole('button', { name: 'Restaurer' }).click();
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(HUDDLE);
});

test('the whole path with the keyboard', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  const press = async (locator: ReturnType<Page['getByRole']>) => {
    await locator.focus();
    await page.keyboard.press('Enter');
  };
  await press(detail(page).getByRole('button', { name: 'Supprimer la réunion' }));
  await press(list(page).getByRole('link', { name: /^Corbeille/ }));
  await press(trashed(page, HUDDLE).getByRole('button', { name: 'Supprimer définitivement' }));
  const confirm = page.getByRole('dialog', { name: 'Supprimer définitivement cette réunion ?' });
  await expect(confirm).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(confirm).toBeHidden();
  await press(trashed(page, HUDDLE).getByRole('button', { name: 'Restaurer' }));
  await expect(detail(page).getByRole('heading', { level: 1 })).toHaveText(HUDDLE);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`the trash has no WCAG A/AA violation (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: scheme });
    await openMeeting(page, HUDDLE);
    await detail(page).getByRole('button', { name: 'Réunion confidentielle' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Marquer confidentielle' }).click();
    await remove(page);
    await openTrash(page);
    await expect(trashed(page, HUDDLE)).toContainText('Confidentielle');
    await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
    await page.waitForTimeout(400);
    const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
    expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
  });
}

test('a note’s link to a trashed meeting says it is in the trash and offers to open it', async ({ page }) => {
  await openMeeting(page, HUDDLE);
  const id = page.url().split('/meetings/')[1];
  await remove(page);
  await page.goto('/#/notes');
  await expect(page.getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const note = await page.evaluate(
    (body) => (window as unknown as { __stenoMock: { createMemo(t: string, b: string): number } }).__stenoMock.createMemo('Suivi', body),
    `Voir [le huddle](steno:meeting/${id}) demain.`,
  );
  await page.goto(`/#/notes/${note}`);
  const chip = page.locator('.cm-ref');
  await expect(chip).toContainText('Supprimé');
  await chip.click();
  await expect(page.getByText('Cette réunion est dans la corbeille.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Ouvrir la corbeille' }).click();
  await expect(trashed(page, HUDDLE)).toBeVisible();
});
