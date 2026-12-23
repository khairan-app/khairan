// A meeting's requests in a narrow panel (#1260): the card's header wraps inside the card, the
// duration stays on one line, and the question field shows a whole placeholder.
import { expect, test } from '@playwright/test';

const url = '/#/meetings/daily-cygne?tab=requests';

test.describe('at the minimum window size', () => {
  test.use({ viewport: { width: 860, height: 560 } });

  test('a request stays inside its card, header and answer', async ({ page }) => {
    await page.goto(url);
    const cards = page.locator('main article.req');
    await expect(cards.first()).toBeVisible();
    const outside = await cards.evaluateAll((all) =>
      all.flatMap((card) => {
        const edge = card.getBoundingClientRect().right;
        return [...card.querySelectorAll('*')]
          .filter((el) => el.getBoundingClientRect().right > edge)
          .map((el) => el.textContent?.trim());
      }),
    );
    expect(outside).toEqual([]);
    const took = cards.first().getByText(/^en \d/);
    // One line of text.
    expect(await took.evaluate((el) => el.getClientRects().length === 1 && el.getBoundingClientRect().height < 24)).toBe(true);
  });

  test('the question field shows its whole placeholder, with « Demander » inside the panel', async ({ page }) => {
    await page.goto(url);
    const field = page.locator('main').getByRole('textbox', { name: 'Demander à Khairan à propos de cette réunion' });
    await expect(field).toBeVisible();
    await expect
      .poll(() =>
        field.evaluate((input: HTMLInputElement) => {
          const context = document.createElement('canvas').getContext('2d')!;
          context.font = getComputedStyle(input).font;
          return Math.ceil(context.measureText(input.placeholder).width) - input.clientWidth;
        }),
      )
      .toBeLessThanOrEqual(0);
    const form = (await field.locator('xpath=ancestor::form').boundingBox())!;
    const ask = (await page.locator('main').getByRole('button', { name: 'Demander', exact: true }).boundingBox())!;
    expect(ask.x + ask.width).toBeLessThanOrEqual(form.x + form.width);
  });
});

test.describe('in a wide window', () => {
  test.use({ viewport: { width: 1200, height: 780 } });

  test('the header stays on one line and the field keeps its long placeholder', async ({ page }) => {
    await page.goto(url);
    const card = page.locator('main article.req').first();
    await expect(card).toBeVisible();
    expect((await card.locator('header').boundingBox())!.height).toBeLessThanOrEqual(28);
    await expect(page.locator('main').getByPlaceholder('Poser une question sur cette réunion…')).toBeVisible();
  });
});
