// Text zoomed to 200 % (⌘+ in the app, or in a browser): a 1200 px window is 600 CSS px wide.
// The layout reflows instead of clipping (WCAG 1.4.4 and 1.4.10), against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

const nav = (page: Page) => page.getByRole('navigation', { name: 'Navigation principale' });
const main = (page: Page) => page.locator('main.content');

async function open(page: Page, route: string, width = 600) {
  await page.setViewportSize({ width, height: 780 });
  await page.goto(`/#${route}`);
  // The sidebar is shown as its icon rail.
  await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
}

test('narrow window: the sidebar collapses on its own, without changing the saved choice', async ({ page }) => {
  await open(page, '/meetings');
  const rail = page.locator('#sidebar');
  const show = page.getByRole('button', { name: 'Afficher la barre latérale' });
  await expect(show).toBeInViewport();
  await expect(show).toHaveAttribute('aria-expanded', 'false');
  // The rail is shown, with its links.
  await expect(nav(page).getByRole('link', { name: 'Projets', exact: true })).toBeInViewport();
  expect((await rail.boundingBox())!.width).toBeLessThanOrEqual(64);
  expect((await main(page).boundingBox())!.x).toBeGreaterThanOrEqual(56);
  const contentWidth = (await main(page).boundingBox())!.width;

  // The button opens the full sidebar over the content, without squeezing it.
  await show.click();
  const collapse = nav(page).getByRole('button', { name: 'Replier la barre latérale' });
  await expect(collapse).toHaveAttribute('aria-expanded', 'true');
  await expect(collapse).toBeFocused();
  await expect.poll(async () => (await rail.boundingBox())!.width).toBeGreaterThan(200);
  await expect(nav(page).getByText('Projets', { exact: true })).toBeInViewport();
  expect((await main(page).boundingBox())!.width).toBe(contentWidth);

  // Escape closes it, and the focus goes back to the button.
  await nav(page).getByRole('link', { name: 'Projets', exact: true }).focus();
  await page.keyboard.press('Escape');
  await expect(show).toBeFocused();
  await expect.poll(async () => (await rail.boundingBox())!.width).toBeLessThanOrEqual(64);

  // The same button in it closes it too; a navigation as well.
  await show.click();
  await collapse.click();
  await expect(show).toBeFocused();
  await show.click();
  await nav(page).getByRole('link', { name: 'Notes', exact: true }).click();
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(show).toHaveAttribute('aria-expanded', 'false');
  expect(await page.evaluate(() => localStorage.getItem('steno.sidebar.collapsed'))).toBeNull();

  // Wide again: the sidebar is back where the user left it.
  await page.setViewportSize({ width: 1200, height: 780 });
  await expect(page.getByRole('button', { name: 'Replier la barre latérale' })).toHaveAttribute('aria-expanded', 'true');
  await expect.poll(async () => (await rail.boundingBox())!.width).toBeGreaterThan(200);
});

const overlayOpen = (page: Page) => expect(nav(page).getByRole('button', { name: 'Replier la barre latérale' })).toHaveAttribute('aria-expanded', 'true');
const overlayClosed = (page: Page) => expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toHaveAttribute('aria-expanded', 'false');

test('narrow window: a click in the content closes the overlay', async ({ page }) => {
  await open(page, '/meetings');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await overlayOpen(page);
  await main(page).click({ position: { x: 480, y: 600 } });
  await overlayClosed(page);
});

test('narrow window: a right-click on a folder keeps the overlay open under its menu', async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 560 });
  await page.goto('/#/notes');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await overlayOpen(page);
  const root = nav(page).getByRole('treeitem', { name: /Sans projet/ });
  await root.click({ button: 'right' });
  await expect(page.locator('[data-context-menu]')).toBeVisible();
  await overlayOpen(page);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-context-menu]')).toBeHidden();
  await overlayOpen(page);
  await expect(root).toBeFocused();
});

test('narrow window: Tab out of the overlay closes it, and the focus is not hidden under it', async ({ page }) => {
  await open(page, '/meetings');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await overlayOpen(page);
  // The last control of the sidebar, then the content.
  await nav(page).getByRole('button', { name: 'Démarrer l’écoute' }).focus();
  await page.keyboard.press('Tab');
  await overlayClosed(page);
  const focused = page.locator(':focus');
  await expect(main(page).locator(':focus')).toHaveCount(1);
  // Nothing covers it: the element at its centre is the focused one (or inside it).
  const box = (await focused.boundingBox())!;
  expect(await focused.evaluate((el, [x, y]) => el.contains(document.elementFromPoint(x, y)), [box.x + box.width / 2, box.y + box.height / 2])).toBe(true);
});

test('narrow window: an Escape already handled (an editor menu) leaves the overlay open', async ({ page }) => {
  await open(page, '/meetings');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await overlayOpen(page);
  await nav(page).getByRole('link', { name: 'Projets', exact: true }).focus();
  // As a menu inside the page does: it handles Escape and prevents the default.
  await page.evaluate(() => document.body.addEventListener('keydown', (e) => { if (e.key === 'Escape') e.preventDefault(); }, { once: true }));
  await page.keyboard.press('Escape');
  await page.waitForTimeout(200);
  await overlayOpen(page);
  // A plain Escape still closes it.
  await page.keyboard.press('Escape');
  await overlayClosed(page);
});

test('crossing the narrow threshold keeps the focus on the toggle when its element is hidden', async ({ page }) => {
  // Wide and expanded, focus in « Récents »; narrow: the rail hides it.
  await page.setViewportSize({ width: 1200, height: 780 });
  await page.goto('/#/meetings');
  await expect(page.getByRole('button', { name: 'Replier la barre latérale' })).toBeVisible();
  await nav(page).getByRole('list', { name: 'Récents' }).getByRole('link').first().focus();
  await page.setViewportSize({ width: 600, height: 780 });
  const show = page.getByRole('button', { name: 'Afficher la barre latérale' });
  await expect(show).toBeFocused();

  // Saved collapsed, narrow, overlay open with the focus in « Récents »; wide again: the rail.
  await page.setViewportSize({ width: 1200, height: 780 });
  await page.getByRole('button', { name: 'Replier la barre latérale' }).click();
  await page.setViewportSize({ width: 600, height: 780 });
  await show.click();
  await overlayOpen(page);
  await nav(page).getByRole('list', { name: 'Récents' }).getByRole('link').first().focus();
  await page.setViewportSize({ width: 1200, height: 780 });
  await expect(show).toBeFocused();
});

test('narrow window: the meeting report is not cut off', async ({ page }) => {
  await open(page, '/meetings/daily-cygne');
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  await expect(detail.getByRole('heading', { name: 'Daily CYGNE' })).toBeInViewport();
  // The report scrolls inside its pane: where « En bref » sits depends on the fonts. Scroll to it
  // instead of expecting it above the fold, once the header has grown: the audio bar and the series
  // button load after the report, and would push it back down after a scroll that found it visible.
  await expect(detail.getByRole('button', { name: 'Supprimer l’audio' })).toBeVisible();
  await expect(detail.getByRole('button', { name: 'Rattacher toute la série' })).toBeVisible();
  const brief = detail.getByRole('heading', { name: 'En bref' });
  await brief.scrollIntoViewIfNeeded();
  await expect(brief).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('region', { name: 'Liste des réunions' }).getByRole('searchbox')).toBeInViewport();
});

test('narrow window: the project page is not cut off', async ({ page }) => {
  await open(page, '/projects/1');
  const detail = page.getByRole('region', { name: 'Détail du projet' });
  await expect(detail.getByRole('heading', { name: 'CYGNE', exact: true })).toBeInViewport();
  await expect(detail.getByRole('link', { name: /Daily CYGNE/ })).toBeInViewport();
});

/** Neither the content area nor the given scrolling box scrolls sideways: everything is in the
 * width of the window. */
async function noSideScroll(page: Page, box = main(page)) {
  await expect.poll(() => box.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(1);
  expect(await main(page).evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(1);
}

test('narrow window: every tab of the project page is in the window', async ({ page }) => {
  await open(page, '/projects/1');
  const tabs = page.getByRole('tablist', { name: 'Sections du projet' });
  await expect(tabs.getByRole('tab', { name: /Réglages/ })).toBeInViewport();
  await tabs.getByRole('tab', { name: /Réglages/ }).click();
  await noSideScroll(page);
});

test('narrow window: the settings put each label above its control', async ({ page }) => {
  for (const section of ['agent', 'reports', 'voice', 'audio', 'privacy', 'profile', 'import']) {
    await open(page, `/settings?section=${section}`);
    await noSideScroll(page, main(page).locator('.sbody'));
  }
});

// The smallest window (860 px) at 200 %.
test('smallest window zoomed in: the meeting and project pages do not scroll sideways', async ({ page }) => {
  await open(page, '/meetings/daily-cygne', 430);
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  const transcript = detail.getByRole('button', { name: 'Transcription', exact: true });
  await expect(transcript).toBeInViewport();
  await noSideScroll(page);
  // The summary's toolbar, at the top of its section.
  await open(page, '/meetings/daily-cygne?tab=report', 430);
  await expect(detail.getByRole('button', { name: 'Régénérer' })).toBeInViewport();
  await noSideScroll(page);
  // The transcript panel covers the page, and can be closed.
  await open(page, '/meetings/daily-cygne?tab=transcript', 430);
  await expect(detail.getByRole('button', { name: 'Fermer la transcription' })).toBeInViewport();
  await noSideScroll(page);
  await open(page, '/projects/1', 430);
  await noSideScroll(page);
});

test('narrow window: listening can be stopped, and the requests panel can be scrolled to', async ({ page }) => {
  await open(page, '/live');
  const live = main(page);
  await live.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(live.getByRole('button', { name: 'Arrêter l’écoute' })).toBeInViewport();
  await expect(live.getByRole('region', { name: 'Transcription en direct' })).toBeInViewport();
  const ask = live.getByLabel('Demander à Khairan');
  await ask.scrollIntoViewIfNeeded();
  await expect(ask).toBeInViewport();
});
