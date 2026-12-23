// Several meetings put in a project at once (#1293): « Projet… » in the selection bar of the list,
// and « Rattacher des réunions… » on the project page.
import { expect, test, type Page } from '@playwright/test';

const HUDDLE = 'Huddle #equipe-flotte';
const INCIDENT = 'Point incident ms-pricing';
const KEPT = 'Les comptes rendus déjà rédigés gardent l’ancien contexte.';

const list = (page: Page) => page.getByRole('region', { name: 'Liste des réunions' });
const bar = (page: Page) => page.getByRole('toolbar', { name: 'Actions sur la sélection' });
const rowBox = (page: Page, title: string) => list(page).getByRole('checkbox', { name: `Sélectionner « ${title} »`, exact: true });
const message = (page: Page, count: string) => page.getByRole('status').filter({ hasText: `Projet changé pour ${count}.` });

async function checkTwo(page: Page) {
  await page.goto('/#/meetings');
  for (const title of [HUDDLE, INCIDENT]) {
    await rowBox(page, title).focus();
    await page.keyboard.press('Space');
  }
  await expect(bar(page)).toContainText('2 réunions sélectionnées');
}

/** Turns « Brindille » confidential, then comes back without reloading (the fake backend is in the page). */
async function makeBrindilleConfidential(page: Page) {
  await page.goto('/#/projects/2?tab=settings');
  await page.getByRole('checkbox', { name: 'Projet confidentiel' }).check();
  await page.getByRole('dialog').getByRole('button', { name: 'Rendre confidentiel' }).click();
  await expect(page.getByText(/Les réunions du projet sont confidentielles/)).toBeVisible();
}

test('the selection bar puts several meetings in a project, from the keyboard (#1293)', async ({ page }) => {
  await checkTwo(page);
  const button = bar(page).getByRole('button', { name: 'Projet…', exact: true });
  await button.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Changer le projet de 2 réunions' });
  const select = dialog.getByLabel('Projet', { exact: true });
  await expect(select).toBeFocused();
  await select.selectOption({ label: 'CYGNE' });
  await dialog.getByRole('button', { name: 'Changer de projet' }).focus();
  await page.keyboard.press('Enter');

  for (const title of [HUDDLE, INCIDENT]) await expect(list(page).getByRole('link', { name: new RegExp(title) }).locator('.pill.proj')).toContainText('CYGNE');
  // The huddle has a summary.
  await expect(message(page, '2 réunions')).toContainText(KEPT);
});

test('a meeting without a summary: the message says nothing about summaries (#1293)', async ({ page }) => {
  await page.goto('/#/meetings');
  await rowBox(page, '1:1 Thomas').check();
  await bar(page).getByRole('button', { name: 'Projet…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Changer le projet de 1 réunion' });
  await dialog.getByLabel('Projet', { exact: true }).selectOption({ label: 'CYGNE' });
  await dialog.getByRole('button', { name: 'Changer de projet' }).click();
  await expect(message(page, '1 réunion')).toBeVisible();
  await expect(message(page, '1 réunion')).not.toContainText(KEPT);
});

test('a confidential project is confirmed from the selection bar, with the count (#1293)', async ({ page }) => {
  await makeBrindilleConfidential(page);
  await page.getByRole('link', { name: 'Réunions', exact: true }).first().click();
  for (const title of [HUDDLE, INCIDENT]) await rowBox(page, title).check();
  await bar(page).getByRole('button', { name: 'Projet…', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Changer le projet de 2 réunions' });
  await dialog.getByLabel('Projet', { exact: true }).selectOption({ label: 'Brindille' });
  await dialog.getByRole('button', { name: 'Changer de projet' }).click();
  const confirm = page.getByRole('dialog', { name: 'Mettre dans un projet confidentiel ?' });
  await expect(confirm).toContainText('2 réunions deviendront confidentielles');
  await confirm.getByRole('button', { name: 'Changer de projet' }).click();
  await expect(message(page, '2 réunions')).toBeVisible();
});

test('the project page adds several meetings, found by their title, from the keyboard (#1293)', async ({ page }) => {
  await page.goto('/#/projects/1');
  const panel = page.getByRole('tabpanel');
  await panel.getByRole('button', { name: 'Rattacher des réunions…' }).focus();
  await page.keyboard.press('Enter');
  const picker = page.getByRole('dialog', { name: 'Rattacher des réunions sans projet' });
  const search = picker.getByRole('searchbox', { name: 'Rechercher par titre' });
  await expect(search).toBeFocused();
  const choices = picker.getByRole('checkbox');
  await expect(picker.getByRole('button', { name: 'Rattacher', exact: true })).toBeDisabled();

  // Without accents or capitals, as typed quickly.
  await page.keyboard.type('HUDDLE #équipe');
  await expect(choices).toHaveCount(1);
  await page.keyboard.press('Tab');
  await page.keyboard.press('Space');
  await search.fill('incident');
  await expect(choices).toHaveCount(1);
  await choices.first().check();
  // A meeting hidden by the search stays checked.
  await search.fill('');
  await expect(picker.getByRole('checkbox', { name: new RegExp(HUDDLE) })).toBeChecked();
  await search.focus();
  await page.keyboard.press('Enter');

  await expect(picker).toBeHidden();
  for (const title of [HUDDLE, INCIDENT]) await expect(panel.getByRole('link', { name: new RegExp(title) })).toBeVisible();
  await expect(message(page, '2 réunions')).toContainText(KEPT);
});

test('a confidential project confirms the meetings added from its page, with the count (#1293)', async ({ page }) => {
  await makeBrindilleConfidential(page);
  await page.getByRole('tab', { name: /^Réunions/ }).click();
  const panel = page.getByRole('tabpanel');
  await panel.getByRole('button', { name: 'Rattacher des réunions…' }).click();
  const picker = page.getByRole('dialog', { name: 'Rattacher des réunions sans projet' });
  for (const title of [HUDDLE, INCIDENT]) await picker.getByRole('checkbox', { name: new RegExp(title) }).check();
  const add = picker.getByRole('button', { name: 'Rattacher 2 réunions', exact: true });
  await add.click();
  const confirm = page.getByRole('dialog', { name: 'Mettre dans un projet confidentiel ?' });
  await expect(confirm).toContainText('2 réunions deviendront confidentielles');

  // Refused: nothing moves, the choice is kept.
  await confirm.getByRole('button', { name: 'Annuler' }).click();
  await expect(picker.getByRole('checkbox', { name: new RegExp(HUDDLE) })).toBeChecked();
  await add.click();
  await confirm.getByRole('button', { name: 'Changer de projet' }).click();
  await expect(picker).toBeHidden();
  for (const title of [HUDDLE, INCIDENT]) await expect(panel.getByRole('link', { name: new RegExp(title) })).toBeVisible();
});

// The list is about 330 px wide: the actions of the bar stay on one line, whole.
for (const lang of ['fr', 'en'] as const) {
  for (const [width, height] of [[1200, 780], [860, 560]] as const) {
    test(`the actions of the selection bar hold on one line at ${width}×${height} in ${lang} (#1293)`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      if (lang === 'en') {
        await page.goto('/#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        await page.getByRole('button', { name: 'Enregistrer' }).click();
        await expect(page.locator('html')).toHaveAttribute('lang', 'en');
        await page.locator('nav#sidebar').getByRole('link', { name: 'Meetings', exact: true }).click();
      } else await page.goto('/#/meetings');
      for (const i of [0, 1]) await page.locator('.mlist input[type="checkbox"]').nth(i).check();
      const toolbar = page.getByRole('toolbar');
      await expect(toolbar.getByRole('button', { name: lang === 'en' ? 'Project…' : 'Projet…', exact: true })).toBeVisible();
      const shape = await toolbar.evaluate((el) => {
        // Clearing sits beside the count.
        const buttons = [...el.querySelectorAll('.acts button')];
        const edge = el.getBoundingClientRect().right;
        return {
          lines: new Set(buttons.map((b) => Math.round(b.getBoundingClientRect().top))).size,
          cut: buttons.filter((b) => b.scrollWidth > b.clientWidth + 1 || b.getBoundingClientRect().right > edge).length,
        };
      });
      expect(shape).toEqual({ lines: 1, cut: 0 });
    });
  }
}
