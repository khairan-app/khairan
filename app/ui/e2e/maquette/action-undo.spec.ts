// Ticking an action shows a message with « Annuler », which puts it back where it was (#1257),
// against the fake backend (mock.ts), on each screen with an action list.
import { expect, test, type Page } from '@playwright/test';

const screens = [
  { name: 'the home screen', route: '/today', text: 'Ajouter la reprise sur erreur dans ms-booking' },
  { name: 'the actions screen', route: '/actions', text: 'Ajouter la reprise sur erreur dans ms-booking' },
  { name: 'a project', route: '/projects/1?tab=actions', text: 'Ajouter la reprise sur erreur dans ms-booking' },
  { name: 'a person', route: '/people/sophie', text: 'Rédiger l\'ADR export Brindille' },
];

const boxes = (page: Page) => page.locator('main input.tick');
const labels = (page: Page) => boxes(page).evaluateAll((all) => all.map((b) => b.getAttribute('aria-label')));

for (const s of screens) {
  test(`« Annuler » puts back an action ticked on ${s.name}`, async ({ page }) => {
    await page.goto(`/#${s.route}`);
    const box = page.locator('main').getByRole('checkbox', { name: `Fait : ${s.text}`, exact: true });
    await expect(box).toBeVisible();
    const before = await labels(page);

    await box.focus();
    await page.keyboard.press('Space');
    const message = page.getByRole('status').filter({ hasText: 'Action marquée comme faite.' });
    await expect(message).toHaveCount(1);
    await expect(message).toContainText(s.text);
    await expect(box).toHaveCount(0);

    // With the keyboard only: the message's button is further down the tab order.
    const undo = message.getByRole('button', { name: 'Annuler' });
    for (let i = 0; i < 80 && !(await undo.evaluate((b) => b === document.activeElement)); i++) await page.keyboard.press('Tab');
    await expect(undo).toBeFocused();
    await page.keyboard.press('Enter');

    await expect(message).toHaveCount(0);
    await expect(box).not.toBeChecked();
    await expect(box).toBeFocused();
    expect(await labels(page)).toEqual(before);
  });
}
