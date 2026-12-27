// A summary whose agent is not installed (#1310): the meeting page leads to a written summary.
import { expect, test } from '@playwright/test';

type Mock = { __stenoMock: { agentMissing(id: string): void } };

test('the user picks another installed agent, which writes the summary', async ({ page }) => {
  await page.goto('/#/meetings/daily-cygne');
  await expect(page.locator('article.report')).toBeVisible();
  await page.evaluate(() => (window as unknown as Mock).__stenoMock.agentMissing('daily-cygne'));
  await expect(page.getByText('Claude Code n’est pas installé.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Ouvrir Réglages → Agent IA', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Utiliser Codex pour ce compte rendu', exact: true }).click();
  await expect(page.locator('article.report')).toBeVisible({ timeout: 8000 });
});

test('860×560: every choice stays inside the meeting page', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/meetings/daily-cygne');
  await expect(page.locator('article.report')).toBeVisible();
  await page.evaluate(() => (window as unknown as Mock).__stenoMock.agentMissing('daily-cygne'));
  const empty = page.locator('.empty', { hasText: 'Claude Code n’est pas installé.' });
  // The other agents come a moment later: until then, there is only « Réessayer » to measure.
  await expect(empty.getByRole('button')).toHaveCount(5);
  const area = (await empty.boundingBox())!;
  for (const button of await empty.getByRole('button').all()) {
    const box = (await button.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(area.x);
    expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width);
  }
});
