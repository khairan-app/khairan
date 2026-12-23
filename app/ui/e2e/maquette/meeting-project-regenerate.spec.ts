// The message after a change of project regenerates the summary from its button (#1294).
import { expect, test } from '@playwright/test';

for (const [width, height] of [[1200, 780], [860, 560]] as const) {
  test(`at ${width}×${height}, « Régénérer » in the message about the project, from the keyboard (#1294)`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/#/meetings/daily-cygne');
    const detail = page.getByRole('region', { name: 'Détail de la réunion' });
    await expect(detail.getByRole('region', { name: 'En bref' })).toBeVisible();
    await detail.getByRole('combobox', { name: 'Projet de la réunion' }).selectOption({ label: 'Brindille' });

    const message = page.getByRole('status').filter({ hasText: 'Projet changé.' });
    const button = message.getByRole('button', { name: 'Régénérer' });
    await expect(button).toBeInViewport({ ratio: 1 });
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(message).toHaveCount(0);
    await expect(detail.getByRole('button', { name: 'Régénération…' })).toBeDisabled();
  });
}
