// Note templates (#1172) against the fake backend: saving a note as one, starting a note from one,
// inserting one with `/`, and renaming and deleting them.
import { expect, test, type Page } from '@playwright/test';

type Mock = {
  createMemo(title: string, body: string): number;
  memoBody(id: number): string;
  invokeNow(cmd: string, args?: Record<string, unknown>): unknown;
};
const mock = <T>(page: Page, cmd: string, args: Record<string, unknown> = {}) =>
  page.evaluate(([c, a]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow(c as string, a as Record<string, unknown>), [cmd, args] as const) as Promise<T>;

const main = (page: Page) => page.locator('main');
const bodyField = (page: Page) => main(page).getByRole('textbox', { name: 'Texte de la note' });
const titleField = (page: Page) => main(page).getByRole('textbox', { name: 'Titre' });
const templatesButton = (page: Page) => main(page).getByRole('button', { name: 'Nouvelle note depuis un modèle' });
const dialog = (page: Page) => page.getByRole('dialog').last();

const BUILT_IN = ['Entretien en tête-à-tête', 'Revue de la semaine', 'Fiche de lecture'];

/** Opens the Notes page on a note made for the test. */
async function note(page: Page, title: string, body: string, extra: Record<string, unknown> = {}): Promise<number> {
  await page.goto('/#/notes');
  await expect(main(page).getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const { id } = await mock<{ id: number }>(page, 'create_memo', { title, body, ...extra });
  await page.goto(`/#/notes/${id}`);
  await expect(bodyField(page)).toBeVisible();
  await expect(titleField(page)).toHaveValue(title);
  return id;
}

const saveAs = async (page: Page) => {
  await main(page).getByRole('button', { name: 'Actions sur la note' }).click();
  await page.getByRole('menuitem', { name: 'Enregistrer comme modèle…' }).click();
};

async function saveTemplate(page: Page, name?: string) {
  await saveAs(page);
  if (name !== undefined) await dialog(page).getByRole('textbox', { name: 'Nom du modèle' }).fill(name);
  await dialog(page).getByRole('button', { name: 'Enregistrer' }).click();
}

const menuNames = async (page: Page) => {
  await templatesButton(page).click();
  const names = await page.getByRole('menuitem').allInnerTexts();
  await page.keyboard.press('Escape');
  return names.map((n) => n.trim());
};

test('a note saved as a template is offered before the built-in ones, and starts a new note', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-03-02T14:05:00+01:00') });
  const id = await note(page, 'Point hebdo', '## {titre} du {date} à {heure}\n\n{inconnu}');
  await mock(page, 'set_memo_tags', { id, tags: ['revue'] });
  await saveAs(page);
  await expect(dialog(page).getByRole('textbox', { name: 'Nom du modèle' })).toHaveValue('Point hebdo');
  await dialog(page).getByRole('button', { name: 'Enregistrer' }).click();
  await expect(page.getByText('Modèle « Point hebdo » enregistré.')).toBeVisible();
  await expect.poll(() => menuNames(page)).toEqual(['Point hebdo', ...BUILT_IN, 'Gérer les modèles…']);

  await templatesButton(page).click();
  await page.getByRole('menuitem', { name: 'Point hebdo' }).click();
  await expect(page).not.toHaveURL(new RegExp(`/notes/${id}$`));
  await expect(titleField(page)).toHaveValue('');
  await expect(main(page).getByText('revue', { exact: true }).first()).toBeVisible();
  const made = Number(page.url().split('/').pop());
  const text = await page.evaluate((n) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(n), made);
  expect(text).toBe('##  du 2 mars 2026 à 14:05\n\n{inconnu}');
});

test('the button itself and the built-in templates', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-03-02T14:05:00+01:00') });
  await page.goto('/#/notes');
  await templatesButton(page).click();
  await page.getByRole('menuitem', { name: 'Revue de la semaine' }).click();
  await expect(bodyField(page)).toContainText('Semaine du 2 mars 2026');
  await main(page).getByRole('link', { name: 'Nouvelle note' }).click();
  await expect(bodyField(page)).toHaveText(/^(Écrivez votre note…)?$/);
});

test('a name already used says so and proposes to replace the template', async ({ page }) => {
  await note(page, 'Hebdo', 'premier texte');
  await saveTemplate(page);
  await bodyField(page).click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('second texte');
  await saveTemplate(page, 'HEBDO');
  await expect(dialog(page)).toContainText('Un modèle porte déjà ce nom.');
  await dialog(page).getByRole('button', { name: 'Remplacer' }).click();
  await expect(page.getByText('Modèle « HEBDO » enregistré.', { exact: true })).toBeVisible();
  const list = await mock<{ id: number; name: string; builtin: boolean }[]>(page, 'list_note_templates');
  const own = list.filter((t) => !t.builtin);
  expect(own.map((t) => t.name)).toEqual(['HEBDO']);
  expect((await mock<{ body: string }>(page, 'get_note_template', { id: own[0].id })).body).toBe('second texte');
});

test('the save dialog says that attached files are not kept', async ({ page }) => {
  await note(page, 'Plans', 'Voir [plan](steno:file/7)');
  await saveAs(page);
  await expect(dialog(page)).toContainText('Les fichiers joints ne sont pas gardés dans le modèle : leurs références deviennent leur nom en texte.');
});

test('a note made from a confidential template is confidential, and `/` keeps it out of a public note', async ({ page }) => {
  const source = await note(page, 'Secret', 'texte réservé', { confidential: true });
  await saveTemplate(page);

  await templatesButton(page).click();
  await page.getByRole('menuitem', { name: 'Secret' }).click();
  await expect(page).not.toHaveURL(new RegExp(`/notes/${source}$`));
  await expect(titleField(page)).toHaveValue('');
  await expect(bodyField(page)).toContainText('texte réservé');
  const made = await mock<{ confidential: boolean }>(page, 'get_memo', { id: Number(page.url().split('/').pop()) });
  expect(made.confidential).toBe(true);

  const offered = async () => {
    await bodyField(page).click();
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.type('\n\n/mod');
    await page.getByRole('option', { name: 'Modèle…' }).click();
    await expect(dialog(page).getByRole('combobox')).toBeVisible();
    const names = await dialog(page).locator('option').allTextContents();
    await dialog(page).getByRole('button', { name: 'Annuler' }).click();
    return names.map((n) => n.trim());
  };
  expect(await offered()).toEqual(['Secret', ...BUILT_IN]);
  const { id } = await mock<{ id: number }>(page, 'create_memo', { title: 'Publique', body: 'x' });
  await page.goto(`/#/notes/${id}`);
  await expect(titleField(page)).toHaveValue('Publique');
  expect(await offered()).toEqual(BUILT_IN);
});

test('`/` then « Modèle… » inserts the text at the cursor, and one undo removes it', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-03-02T14:05:00+01:00') });
  const source = await note(page, 'Bloc', '- {title}, {date}\n- fin\n');
  await saveTemplate(page);
  expect(source).toBeGreaterThan(0);
  const { id } = await mock<{ id: number }>(page, 'create_memo', { title: '', body: 'avant\n\naprès' });
  await page.goto(`/#/notes/${id}`);
  await expect(bodyField(page)).toContainText('après');
  await bodyField(page).click();
  await page.keyboard.press('ControlOrMeta+Home');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.type('/mod');
  await page.getByRole('option', { name: 'Modèle…' }).click();
  await dialog(page).getByRole('combobox', { name: 'Modèle' }).selectOption({ label: 'Bloc' });
  await dialog(page).getByRole('button', { name: 'Insérer' }).click();
  const saved = () => page.evaluate((n) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(n), id);
  await expect.poll(saved).toBe('avant\n- , 2 mars 2026\n- fin\n\naprès');
  await expect(bodyField(page)).toBeFocused();
  await page.keyboard.press('ControlOrMeta+z');
  await expect.poll(saved).toBe('avant\n\naprès');
});

test('templates are renamed, and deleted with « Annuler »', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-03-02T14:05:00+01:00') });
  await note(page, 'Alpha', 'texte');
  await saveTemplate(page);
  await saveTemplate(page, 'Bêta');

  const manage = async () => {
    await templatesButton(page).click();
    await page.getByRole('menuitem', { name: 'Gérer les modèles…' }).click();
    return page.getByRole('dialog', { name: 'Modèles de notes' });
  };
  let panel = await manage();
  await expect(panel.getByRole('button', { name: /^(Renommer|Supprimer) «\s(Revue|Fiche|Entretien)/ })).toHaveCount(0);
  await panel.getByRole('button', { name: 'Renommer « Alpha »' }).click();
  await dialog(page).getByRole('textbox', { name: 'Nom du modèle' }).fill('bêta');
  await dialog(page).getByRole('button', { name: 'Enregistrer' }).click();
  await expect(panel.getByText('Un modèle porte déjà ce nom.')).toBeVisible();
  await panel.getByRole('button', { name: 'Renommer « Alpha »' }).click();
  await dialog(page).getByRole('textbox', { name: 'Nom du modèle' }).fill('Gamma');
  await dialog(page).getByRole('button', { name: 'Enregistrer' }).click();
  await expect(panel.getByText('Gamma', { exact: true })).toBeVisible();

  await panel.getByRole('button', { name: 'Supprimer « Gamma »' }).click();
  await expect(panel.getByText('Gamma', { exact: true })).toHaveCount(0);
  await panel.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(panel.getByText('Gamma', { exact: true })).toBeVisible();

  await panel.getByRole('button', { name: 'Supprimer « Gamma »' }).click();
  await panel.getByRole('button', { name: 'Fermer', exact: true }).click();
  await expect.poll(() => menuNames(page)).toEqual(['Bêta', ...BUILT_IN, 'Gérer les modèles…']);
  await page.clock.fastForward(8000);
  await expect.poll(async () => (await mock<{ name: string; builtin: boolean }[]>(page, 'list_note_templates')).filter((t) => !t.builtin).map((t) => t.name)).toEqual(['Bêta']);
});

test('the templates menu works with the keyboard, and stays usable with many long names', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await note(page, 'Source', 'texte');
  const id = Number(page.url().split('/').pop());
  for (let i = 0; i < 200; i++) await mock(page, 'save_note_template', { memoId: id, name: `${String(i).padStart(3, '0')} un nom de modèle volontairement très long pour la fenêtre la plus petite` });
  // Another visit of the page: it reads the templates saved behind its back.
  await page.goto('/#/projects');
  await expect(main(page).getByRole('heading', { name: 'Projets', exact: true })).toBeVisible();
  await page.goto(`/#/notes/${id}`);
  await expect(bodyField(page)).toBeVisible();
  await expect(templatesButton(page)).toBeVisible();
  // Opened before the page has read them, the menu keeps the focus on a built-in template and gets
  // the 200 others above it: open it once they are there.
  await expect.poll(async () => (await menuNames(page)).length).toBe(204);
  await templatesButton(page).press('Enter');
  await expect(page.getByRole('menuitem')).toHaveCount(204);
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem').first()).toBeFocused();
  const box = (await menu.boundingBox())!;
  expect(box.y + box.height).toBeLessThanOrEqual(560);
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(await menu.evaluate((m) => m.scrollWidth <= m.clientWidth)).toBe(true);
  await page.keyboard.press('End');
  await expect(menu.getByRole('menuitem', { name: 'Gérer les modèles…' })).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Modèles de notes' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(templatesButton(page)).toBeFocused();
});

test('a name just deleted can be taken, while « Annuler » is still offered', async ({ page }) => {
  await note(page, 'Alpha', 'texte');
  await saveTemplate(page);
  await saveTemplate(page, 'Bêta');
  await templatesButton(page).click();
  await page.getByRole('menuitem', { name: 'Gérer les modèles…' }).click();
  const panel = page.getByRole('dialog', { name: 'Modèles de notes' });
  await panel.getByRole('button', { name: 'Supprimer « Alpha »' }).click();
  await panel.getByRole('button', { name: 'Renommer « Bêta »' }).click();
  await dialog(page).getByRole('textbox', { name: 'Nom du modèle' }).fill('Alpha');
  await dialog(page).getByRole('button', { name: 'Enregistrer' }).click();
  await expect(panel.getByText('Alpha', { exact: true })).toBeVisible();
  await expect.poll(async () => (await mock<{ name: string; builtin: boolean }[]>(page, 'list_note_templates')).filter((t) => !t.builtin).map((t) => t.name)).toEqual(['Alpha']);
});

test('the name proposed fits, and an untitled confidential note proposes none', async ({ page }) => {
  await note(page, 'é'.repeat(300), 'texte');
  await saveAs(page);
  await expect(dialog(page).getByRole('textbox', { name: 'Nom du modèle' })).toHaveValue('é'.repeat(200));
  await dialog(page).getByRole('button', { name: 'Annuler' }).click();

  const open = async (body: string, confidential: boolean) => {
    const { id } = await mock<{ id: number }>(page, 'create_memo', { title: '', body, confidential });
    await page.goto(`/#/notes/${id}`);
    await expect(bodyField(page)).toContainText(body);
    await saveAs(page);
  };
  await open('une première ligne ordinaire', false);
  await expect(dialog(page).getByRole('textbox', { name: 'Nom du modèle' })).toHaveValue('une première ligne ordinaire');
  await dialog(page).getByRole('button', { name: 'Annuler' }).click();
  await open('une première ligne réservée', true);
  await expect(dialog(page).getByRole('textbox', { name: 'Nom du modèle' })).toHaveValue('');
});
