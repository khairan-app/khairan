// #1262: from the top of the window, the keyboard skips the sidebar (« Aller au contenu ») and, on the
// list screens, the list too (« Aller au détail »).
import { expect, test, type Page } from '@playwright/test';

const skipContent = (page: Page) => page.getByRole('link', { name: 'Aller au contenu', exact: true });
const skipDetail = (page: Page) => page.getByRole('link', { name: 'Aller au détail', exact: true });
const main = (page: Page) => page.locator('main.content');

async function open(page: Page, route: string) {
  await page.goto(`/#${route}`);
  await expect(page.locator('nav#sidebar a.subitem').first()).toBeVisible();
}
/** The link is drawn, and on top where it is. */
async function expectShown(page: Page, name: string) {
  const link = page.getByRole('link', { name, exact: true });
  await expect(link).toBeFocused();
  await expect(link).toBeInViewport({ ratio: 0.99 });
  const onTop = await link.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 40 && r.height >= 24 && [r.left + 2, r.right - 2].every((x) => el.contains(document.elementFromPoint(x, r.top + r.height / 2)));
  });
  expect(onTop, 'whole and on top').toBe(true);
}

test('the first Tab offers to skip to the content, which takes the focus without changing the address', async ({ page }) => {
  await open(page, '/today');
  expect((await skipContent(page).boundingBox())!.width, 'hidden until focused').toBeLessThanOrEqual(1);
  await page.keyboard.press('Tab');
  await expectShown(page, 'Aller au contenu');
  const address = page.url();
  await page.keyboard.press('Enter');
  await expect(main(page)).toBeFocused();
  expect(page.url()).toBe(address);
  await page.keyboard.press('Tab');
  expect(await main(page).evaluate((el) => el.contains(document.activeElement) && el !== document.activeElement)).toBe(true);
  // A click in the content does not focus `main`: the keyboard still scrolls the pane clicked.
  await expect(main(page)).not.toHaveAttribute('tabindex');
  // No detail here: the next stop is the sidebar.
  await expect(skipDetail(page)).toHaveCount(0);
});

for (const [route, inside] of [
  ['/meetings/daily-cygne', 'header.dhead h1'],
  ['/notes/1', '.cm-content'],
  ['/projects/1', '#ppanel'],
] as const) {
  test(`${route}: the second link goes to the open detail`, async ({ page }) => {
    await open(page, route);
    await expect(main(page).locator(inside)).toBeVisible();
    // A new note or meeting may take the focus: start from the top of the window.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await expectShown(page, 'Aller au détail');
    const address = page.url();
    await page.keyboard.press('Enter');
    const detail = main(page).locator('.split > section:not(.listpane)');
    await expect(detail).toBeFocused();
    expect(page.url()).toBe(address);
    await page.keyboard.press('Tab');
    expect(await detail.evaluate((el) => el.contains(document.activeElement) && el !== document.activeElement)).toBe(true);
  });
}

test('a list screen with nothing open has no link to a detail', async ({ page }) => {
  await open(page, '/meetings');
  await expect(skipDetail(page)).toHaveCount(0);
});

test('in a narrow window, the link shows above the sidebar opened over the content', async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 600 });
  await page.goto('/#/today');
  const sidebar = page.locator('nav#sidebar');
  await sidebar.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await expect(sidebar).toHaveClass(/overlay/);
  // Back to the top of the window with the keyboard.
  await skipContent(page).focus();
  await expectShown(page, 'Aller au contenu');
});

test('on macOS, the link shows under the window buttons', async ({ page }) => {
  await open(page, '/today');
  await page.evaluate(() => document.documentElement.classList.add('native-vibrancy'));
  await page.keyboard.press('Tab');
  await expectShown(page, 'Aller au contenu');
  // The window buttons take the first 28 px or so.
  expect((await skipContent(page).boundingBox())!.y).toBeGreaterThanOrEqual(30);
});
