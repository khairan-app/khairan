// A deletion that is still running when a link elsewhere is clicked leaves the user where the link
// led, against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

type Held = { __stenoMock: { slow(cmd: string, ms: number): void }; holdHashchange?: boolean };

const slow = (page: Page, cmd: string) => page.evaluate((c) => (window as unknown as Held).__stenoMock.slow(c, 800), cmd);

test('a meeting deleted while another one is being opened does not send the page back to the list', async ({ page }) => {
  // A link changes the address at once, the route only on `hashchange`: a deletion answered in
  // between must leave the clicked page alone. That order is forced here. The listener is registered
  // before the app's own and, once asked, holds one `hashchange` back until after the answer.
  await page.addInitScript(() => {
    addEventListener('hashchange', (e) => {
      const w = window as unknown as Held;
      if (!w.holdHashchange) return;
      w.holdHashchange = false;
      e.stopImmediatePropagation();
      setTimeout(() => dispatchEvent(new HashChangeEvent('hashchange')), 2500);
    });
  });
  await page.goto('/#/meetings');
  const list = page.getByRole('region', { name: 'Liste des réunions' });
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  await list.getByRole('link', { name: /Huddle #equipe-flotte/ }).click();
  await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Huddle #equipe-flotte');

  await slow(page, 'delete_meeting');
  await detail.getByRole('button', { name: 'Supprimer la réunion' }).click();
  await page.getByRole('dialog', { name: 'Supprimer cette réunion ?' }).getByRole('button', { name: 'Supprimer', exact: true }).click();
  await page.evaluate(() => ((window as unknown as Held).holdHashchange = true));
  await list.getByRole('link', { name: /Point incident ms-pricing/ }).click();

  await expect(page.getByText('Réunion supprimée.', { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/#\/meetings\/[^/]+$/);
  await expect(detail.getByRole('heading', { level: 1 })).toHaveText('Point incident ms-pricing');
});

test('a project deleted while another page is being opened leaves that page', async ({ page }) => {
  await page.goto('/#/projects/1');
  await page.getByRole('button', { name: 'Actions du projet' }).click();
  await slow(page, 'delete_project');
  await page.getByRole('menuitem', { name: 'Supprimer le projet', exact: true }).click();
  await page.getByRole('dialog', { name: 'Supprimer ce projet ?' }).getByRole('button', { name: 'Supprimer le projet' }).click();
  await page.evaluate(() => (location.hash = '#/today'));

  await expect(page.getByText('Projet supprimé.', { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/#\/today$/);
});

test('a project merged while another page is being opened leaves that page', async ({ page }) => {
  await page.goto('/#/projects/1');
  await page.getByRole('button', { name: 'Actions du projet' }).click();
  await page.getByRole('menuitem', { name: 'Fusionner dans un autre projet…' }).click();
  await page.getByRole('combobox', { name: 'Projet dans lequel fusionner' }).selectOption('2');
  await slow(page, 'merge_projects');
  await page.getByRole('button', { name: 'Fusionner', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Fusionner', exact: true }).click();
  await page.evaluate(() => (location.hash = '#/today'));

  await expect(page.getByText('Projets fusionnés.', { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/#\/today$/);
});

test('a note deleted from its editor while another page is being opened leaves that page', async ({ page }) => {
  await page.goto('/#/notes');
  await page.getByRole('region', { name: 'Liste des notes' }).getByRole('link', { name: /Atelier du jeudi/ }).click();
  await page.getByRole('button', { name: 'Actions sur la note' }).click();
  await slow(page, 'delete_memo');
  await page.getByRole('menuitem', { name: 'Supprimer', exact: true }).click();
  await page.getByRole('dialog', { name: 'Supprimer cette note ?' }).getByRole('button', { name: 'Supprimer', exact: true }).click();
  await page.evaluate(() => (location.hash = '#/today'));

  await expect(page.getByText('Note déplacée dans la corbeille.')).toBeVisible();
  await expect(page).toHaveURL(/#\/today$/);
});
