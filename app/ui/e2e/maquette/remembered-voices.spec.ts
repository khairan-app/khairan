// Remembered voices (#1029) on the fake backend: `?voices` turns the switch on, with « Léa Martin »
// remembered. In the daily meeting, « Eux-1 » (Marie) can be remembered and « Eux-2 » (shown « Intervenant 2 ») sounds like
// Léa Martin.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { measureLayout } from './layout-audit';
import { measureTargets } from './target-audit';

const panel = (page: Page) => page.locator('#transcript-panel');
const box = (page: Page) => panel(page).getByRole('checkbox', { name: 'Se souvenir de sa voix sur cet ordinateur' });
const nameField = (page: Page, label: string) => panel(page).getByRole('textbox', { name: `Nom affiché pour ${label}` });
/** The speaker's button in the list of speakers, above the sentences. */
const speaker = (page: Page, shown: string) => panel(page).getByRole('button', { name: `Renommer ${shown}`, exact: true }).first();
const yes = (page: Page) => panel(page).getByRole('button', { name: 'Oui, nommer Intervenant 2 « Léa Martin »', exact: true });
const no = (page: Page) => panel(page).getByRole('button', { name: 'Non, Intervenant 2 n’est pas Léa Martin', exact: true });

const open = async (page: Page, query = '?voices') => {
  await page.goto(`/${query}#/meetings/daily-cygne?tab=transcript`);
  await expect(panel(page).locator('li.seg').first()).toBeVisible();
};

test('by mouse: the box is not ticked, a click on it keeps the field, Enter saves both', async ({ page }) => {
  await open(page);
  await speaker(page, 'Marie').click();
  await expect(box(page)).not.toBeChecked();
  await panel(page).getByText('Se souvenir de sa voix sur cet ordinateur').click();
  await expect(box(page)).toBeChecked();
  await expect(nameField(page, 'Intervenant 1')).toBeVisible();
  await nameField(page, 'Intervenant 1').fill('Nadia Roux');
  await nameField(page, 'Intervenant 1').press('Enter');
  await speaker(page, 'Nadia Roux').click();
  await expect(panel(page).getByText('Sa voix est déjà mémorisée.', { exact: true })).toBeVisible();
  await expect(box(page)).toHaveCount(0);
});

test('by keyboard: Tab reaches the box without saving, Enter saves both', async ({ page }) => {
  await open(page);
  await speaker(page, 'Marie').focus();
  await page.keyboard.press('Enter');
  await expect(nameField(page, 'Intervenant 1')).toBeFocused();
  await nameField(page, 'Intervenant 1').fill('Nadia Roux');
  await page.keyboard.press('Tab');
  await expect(box(page)).toBeFocused();
  await page.keyboard.press('Space');
  await expect(box(page)).toBeChecked();
  await page.keyboard.press('Enter');
  await expect(speaker(page, 'Nadia Roux')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel(page).getByText('Sa voix est déjà mémorisée.', { exact: true })).toBeVisible();
});

test('the name is saved when the focus leaves the field and its box, without the box', async ({ page }) => {
  await open(page);
  await speaker(page, 'Marie').click();
  await nameField(page, 'Intervenant 1').fill('Nadia Roux');
  await panel(page).locator('li.seg').first().click();
  await expect(speaker(page, 'Nadia Roux')).toBeVisible();
  await speaker(page, 'Nadia Roux').click();
  await expect(box(page)).not.toBeChecked();
});

test('no box for « Moi », for a name already remembered, nor with the switch off', async ({ page }) => {
  await open(page);
  await speaker(page, 'Moi').click();
  await expect(panel(page).getByRole('textbox')).toBeVisible();
  await expect(box(page)).toHaveCount(0);
  await panel(page).getByRole('textbox').press('Escape');
  await speaker(page, 'Marie').click();
  await nameField(page, 'Intervenant 1').fill('lea martin');
  await expect(panel(page).getByText('Sa voix est déjà mémorisée.', { exact: true })).toBeVisible();
  await expect(box(page)).toHaveCount(0);
  await nameField(page, 'Intervenant 1').press('Escape');

  await open(page, '?x');
  await speaker(page, 'Marie').click();
  await expect(nameField(page, 'Intervenant 1')).toBeVisible();
  await expect(box(page)).toHaveCount(0);
  await expect(yes(page)).toHaveCount(0);
});

test('a proposed name: yes names the speaker', async ({ page }) => {
  await open(page);
  await expect(panel(page).getByText('Léa Martin ?', { exact: true })).toBeVisible();
  await expect(speaker(page, 'Intervenant 2')).toBeVisible();
  await yes(page).click();
  await expect(speaker(page, 'Léa Martin')).toBeFocused();
  await expect(yes(page)).toHaveCount(0);
});

test('a proposed name: no hides it for good', async ({ page }) => {
  await open(page);
  await no(page).focus();
  await page.keyboard.press('Enter');
  await expect(no(page)).toHaveCount(0);
  await expect(speaker(page, 'Intervenant 2')).toBeFocused();
});

/** Settings → Privacy, the row of the voices. */
const settings = async (page: Page, query = '?voices') => {
  await page.goto(`/${query}#/settings?section=privacy`);
  const toggle = page.getByRole('switch', { name: 'Retenir la voix des personnes' });
  await expect(toggle).toBeVisible();
  return toggle;
};
const people = (page: Page) => page.getByRole('list', { name: 'Voix mémorisées' });

test('the switch is off as installed, with no list', async ({ page }) => {
  await expect(await settings(page, '')).not.toBeChecked();
  await expect(people(page)).toHaveCount(0);
});

test('a remembered person is listed, and forgotten after a confirmation', async ({ page }) => {
  await expect(await settings(page)).toBeChecked();
  await expect(people(page)).toContainText('Léa Martin');
  await expect(people(page)).toContainText('2 réunions');
  await page.getByRole('button', { name: 'Oublier la voix de Léa Martin' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Oublier', exact: true }).click();
  await expect(people(page)).toHaveCount(0);
});

for (const [answer, left] of [['Les garder', 1], ['Les effacer', 0]] as const) {
  test(`turning the switch off asks about the voices: « ${answer} »`, async ({ page }) => {
    const toggle = await settings(page);
    await expect(people(page)).toBeVisible();
    await toggle.click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: answer, exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(toggle).not.toBeChecked();
    await expect(people(page)).toHaveCount(left);
  });
}

const inView = async (l: Locator) => {
  await l.scrollIntoViewIfNeeded();
  await expect(l).toBeInViewport({ ratio: 0.99 });
};

/** No layout defect under `root` and every control large enough, once a change of screen is over. */
const settled = async (page: Page, root = 'body') => {
  await expect.poll(async () => (await measureLayout(page, root)).defects).toEqual([]);
  await expect.poll(() => measureTargets(page, root)).toEqual([]);
};

for (const lang of ['fr', 'en'] as const) {
  for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
    test(`at ${size.width}×${size.height} (${lang}): the proposal, the box and the list fit and can be clicked`, async ({ page }) => {
      await page.setViewportSize(size);
      // The fake backend's settings say French: English is chosen there, as a user would.
      if (lang === 'en') {
        await page.goto('/?voices#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        await expect(page.locator('[data-save-status]')).toHaveText('Saved');
      }
      const text = (fr: string, en: string) => (lang === 'fr' ? fr : en);
      await open(page);
      const accept = panel(page).getByRole('button', { name: text('Oui, nommer Intervenant 2 « Léa Martin »', 'Yes, name Speaker 2 “Léa Martin”'), exact: true });
      await inView(accept);
      await settled(page);
      await panel(page).getByRole('button', { name: text('Renommer Marie', 'Rename Marie'), exact: true }).first().click();
      const tick = panel(page).getByRole('checkbox', { name: text('Se souvenir de sa voix sur cet ordinateur', 'Remember their voice on this computer') });
      await inView(tick);
      // The box opens over what is below the field, as a menu does: it is measured on its own.
      await settled(page, '.sp-edit');

      await page.goto('/?voices#/settings?section=privacy');
      await inView(page.getByRole('button', { name: text('Oublier la voix de Léa Martin', 'Forget Léa Martin’s voice'), exact: true }));
      await settled(page);
    });
  }
}
