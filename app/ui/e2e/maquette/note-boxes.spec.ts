// The checkboxes written in notes, in « Décisions & actions » (#1324), against the fake backend.
import { expect, test, type Page } from '@playwright/test';
import { measureLayout } from './layout-audit';

// As `window-sizes.spec.ts`: no page transition under the measure.
test.use({ contextOptions: { reducedMotion: 'reduce' } });

async function writeNote(page: Page, title: string, lines: string[]) {
  await page.goto('/#/notes/new');
  await page.getByRole('textbox', { name: 'Titre de la note' }).fill(title);
  await page.locator('[data-memo-body]').click();
  await page.keyboard.insertText(lines.join('\n'));
}
/** By the sidebar, as a person does: the fake backend keeps its notes while the page stays. */
const toActions = async (page: Page) => {
  await page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name: 'Décisions & actions' }).click();
  await expect(page.getByRole('heading', { name: 'Décisions & actions', exact: true })).toBeVisible();
};
const group = (page: Page) => page.getByRole('region', { name: 'À cocher dans vos notes' });

test('a box written in a note is ticked from « Décisions & actions », put back, and found in the note', async ({ page }) => {
  // Typed and left at once: nothing typed is lost on the way.
  await writeNote(page, 'Courses', ['- [ ] Acheter des **piles**', '- [ ] Réserver la salle', '```', '- [ ] dans le code', '```']);
  await toActions(page);
  const box = group(page).getByRole('checkbox', { name: 'Fait : Acheter des piles', exact: true });
  await expect(box).toBeVisible();
  await expect(group(page).getByRole('checkbox')).toHaveCount(2);

  await box.focus();
  await page.keyboard.press('Space');
  const message = page.getByRole('status').filter({ hasText: 'Case cochée.' });
  await expect(message).toContainText('Acheter des piles');
  await expect(box).toHaveCount(0);
  await expect(group(page).getByRole('checkbox', { name: 'Fait : Réserver la salle', exact: true })).toBeFocused();

  await message.getByRole('button', { name: 'Annuler' }).click();
  await expect(box).not.toBeChecked();

  await box.click();
  await expect(box).toHaveCount(0);
  await group(page).getByRole('link', { name: 'Réserver la salle', exact: true }).click();
  await expect(page).toHaveURL(/#\/notes\/\d+\?find=/);
  await expect(page.locator('[data-memo-body]')).toContainText('Réserver la salle');
  await toActions(page);
  await page.getByLabel('Statut', { exact: true }).selectOption('done');
  await expect(group(page).getByRole('checkbox', { name: 'Fait : Acheter des piles', exact: true })).toBeChecked();
});

for (const [width, height] of [[1200, 780], [860, 560]]) {
  test(`the group of boxes fits a ${width}×${height} window`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await writeNote(page, 'Préparation de la réunion trimestrielle avec toutes les équipes du projet', [
      '- [ ] Relire le plan détaillé avant de l’envoyer à toute l’équipe, avec les annexes et le budget prévisionnel',
      ...Array.from({ length: 24 }, (_, i) => `- [ ] point ${i + 1}`),
    ]);
    await toActions(page);
    await expect(group(page).getByRole('link', { name: 'Voir les 5 autres dans la note' })).toBeVisible();
    // The group is under every action: the link beside the filters goes down to it.
    await page.getByRole('button', { name: 'Aller aux cases de vos notes' }).click();
    const heading = group(page).getByRole('heading', { name: 'À cocher dans vos notes' });
    await expect(heading).toBeFocused();
    await expect(heading).toBeInViewport();
    expect((await measureLayout(page, 'main')).defects).toEqual([]);
  });
}

type Mock = { invokeNow(cmd: string, args?: Record<string, unknown>): unknown };

/**
 * Notes created one after the other, so the last one is listed first. Given to the fake backend
 * directly: typed, each note is saved a while after the next one is started, and a save that falls
 * in a later second changes their order.
 */
async function writeNotes(page: Page, notes: [string, string[]][]) {
  await page.goto('/#/notes');
  await expect(page.getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  await page.evaluate((all) => {
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    for (const [title, boxes] of all) mock.invokeNow('create_memo', { title, body: boxes.map((b) => `- [ ] ${b}`).join('\n') });
  }, notes);
}
const titles = (page: Page) => group(page).locator('h3').allTextContents();
const boxNamed = (page: Page, text: string) => group(page).getByRole('checkbox', { name: `Fait : ${text}`, exact: true });

/** Ticks two boxes of « Phare », the second note listed, without moving the pointer or the focus. */
async function tickTwice(page: Page, how: 'mouse' | 'keyboard') {
  const first = boxNamed(page, 'phare 1');
  await first.scrollIntoViewIfNeeded();
  const before = await titles(page);
  expect(before[1].trim()).toBe('Phare');
  if (how === 'mouse') {
    const at = (await first.boundingBox())!;
    const press = () => page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
    await press();
    await expect(first).toHaveCount(0);
    await press();
  } else {
    await first.focus();
    await page.keyboard.press('Space');
    await expect(first).toHaveCount(0);
    await expect(boxNamed(page, 'phare 2')).toBeFocused();
    await page.keyboard.press('Space');
  }
  await expect(boxNamed(page, 'phare 2')).toHaveCount(0);
  await expect(boxNamed(page, 'phare 3')).toBeVisible();
  expect(await titles(page)).toEqual(before);
}

const PHARE: [string, string[]] = ['Phare', ['phare 1', 'phare 2', 'phare 3']];

for (const how of ['mouse', 'keyboard'] as const) {
  test(`two boxes of the second note are ticked in a row, with the ${how}`, async ({ page }) => {
    await writeNotes(page, [['Courses', ['pain']], PHARE, ['Longue liste', ['case 1', 'case 2']]]);
    await toActions(page);
    await tickTwice(page, how);
  });

  test(`and after « Afficher plus », with the ${how}`, async ({ page }) => {
    test.slow();
    // 20 notes a page: « Courses » comes with the second one.
    const others = Array.from({ length: 18 }, (_, i): [string, string[]] => [`Note ${i}`, [`ligne ${i}`]]);
    await writeNotes(page, [['Courses', ['pain']], ...others, PHARE, ['Longue liste', ['case 1', 'case 2']]]);
    await toActions(page);
    await page.getByRole('button', { name: 'Afficher plus' }).click();
    await expect(boxNamed(page, 'pain')).toBeVisible();
    await tickTwice(page, how);
  });
}
