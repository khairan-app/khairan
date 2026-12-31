// The quick panel and quick capture are transparent windows, whose shape the page draws. On a Mac the system puts
// a material behind the page. On Windows and Linux there is none: what lies behind the window would be read
// through the page.
import { expect, test } from '@playwright/test';
import { LONGEST, tellProblems } from './listening-problems';

const WINDOWS = [
  { name: 'the quick panel', url: '/#/tray', shape: 'div.tray' },
  { name: 'quick capture', url: '/capture.html', shape: '.capwin' },
];

for (const { name, url, shape } of WINDOWS) {
  for (const colorScheme of ['light', 'dark'] as const) {
    test(`${name} hides what is behind its window (${colorScheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.goto(url);
      await expect(page.locator(shape)).toBeVisible();
      // What `platform.ts` puts there in the app on Windows and Linux.
      await page.evaluate(() => document.documentElement.classList.add('transparent-panel'));
      const opacity = await page.locator(shape).evaluate((el) => {
        const canvas = document.createElement('canvas').getContext('2d')!;
        canvas.fillStyle = getComputedStyle(el).backgroundColor;
        canvas.fillRect(0, 0, 1, 1);
        return canvas.getImageData(0, 0, 1, 1).data[3] / 255;
      });
      expect(opacity).toBe(1);
    });
  }
}

// The text of Windows can be made more than twice as large (Settings, Accessibility): the windows grow with it, as far as
// the screen goes. On a laptop's screen, their page is then this low.
const whole = { ratio: 1 };

test('the quick panel on a screen too low for it: the rest is reached by scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 274 });
  await page.goto('/#/tray');
  const open = page.getByRole('button', { name: 'Ouvrir Khairan' });
  // What the core tells once the panel is drawn: a call, and the projects. They push the rest down.
  await expect(page.getByText('Appel Teams détecté')).toBeVisible();
  await expect(page.getByRole('combobox', { name: 'Projet de la réunion' })).toBeVisible();
  await expect(open).toBeInViewport(whole);
  await expect(page.getByRole('button', { name: 'Démarrer l’écoute' })).toBeInViewport(whole);
  await page.mouse.move(180, 140);
  await page.mouse.wheel(0, 170);
  await expect(page.getByRole('textbox', { name: 'Demande rapide' })).toBeInViewport(whole);
  await page.mouse.wheel(0, 2000);
  await expect(page.getByRole('listitem').last()).toBeInViewport(whole);
  await expect(open).toBeInViewport(whole);
});

test('the quick panel on a screen too low for it, while listening: what stops it stays in sight', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 274 });
  await page.goto('/#/tray');
  await page.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await expect(page.getByRole('button', { name: 'Copier le message' })).toBeVisible();
  const stop = page.getByRole('button', { name: 'Arrêter l’écoute' });
  await expect(stop).toBeInViewport(whole);
  await page.mouse.move(180, 100);
  await page.mouse.wheel(0, 60);
  await expect(page.locator('.now').getByText('Micro', { exact: true })).toBeInViewport(whole);
  await expect(stop).toBeInViewport(whole);
});

// What is wrong with the listening is told in the panel too (#1720): long as it can be, it neither takes the place of the
// button that stops, nor goes out of the panel, on a low screen or on one of the usual height.
for (const height of [274, 420, 540]) {
  test(`the quick panel ${height} pixels high, with problems to tell: what stops is in sight, and both are read whole`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height });
    await page.goto('/#/tray');
    await page.getByRole('button', { name: 'Démarrer l’écoute' }).click();
    const stop = page.getByRole('button', { name: 'Arrêter l’écoute' });
    await expect(stop).toBeInViewport(whole);
    await tellProblems(page);
    const notice = page.locator('.now p.told');
    const failure = page.locator('.now p.err');
    await expect(failure).toBeVisible();
    await expect(stop).toBeInViewport(whole);
    for (const message of [notice, failure]) {
      // Below the buttons, which stick to the bottom of a very low panel: the middle of the screen is clear of them.
      await message.evaluate((el) => el.scrollIntoView({ block: 'center' }));
      await expect(message).toBeInViewport(whole);
    }
    // Neither wider than the panel nor scrolled sideways.
    for (const part of ['div.tray', '.now', '.middle', '.now p.told', '.now p.err']) {
      expect(await page.locator(part).evaluate((el) => el.scrollWidth - el.clientWidth), part).toBeLessThanOrEqual(0);
    }
    await expect(page.getByRole('button', { name: 'Ouvrir Khairan' })).toBeInViewport(whole);
    await page.mouse.move(180, height / 2);
    await page.mouse.wheel(0, 3000);
    await expect(page.getByRole('listitem').last()).toBeInViewport(whole);
  });
}

// At its usual height, with the reminder of consent above them, nothing has to be scrolled to read them, and the buttons
// stay where they were: a click must not land beside.
for (const lang of ['fr', 'en'] as const) {
  for (const which of ['both', 'alone'] as const) {
    test(`the quick panel at its usual height, in ${lang}, longest messages (${which}): read whole without scrolling, and no button moves`, async ({ page }) => {
      await page.setViewportSize({ width: 360, height: 540 });
      if (lang === 'en') {
        await page.goto('/#/settings?section=profile');
        await page.getByLabel('Langue').selectOption('en');
        // Reloading before the save has landed would lose it.
        await expect(page.locator('[data-save-status]')).toHaveText('Saved');
        await page.goto('/#/tray');
        await page.reload();
      } else await page.goto('/#/tray');
      await page.getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }).click();
      await expect(page.getByRole('button', { name: /^(Copier le message|Copy message)$/ })).toBeVisible();
      await expect(page.locator('html')).toHaveAttribute('lang', lang);
      const buttons = () => page.locator('.now .ctl > *').evaluateAll((all) => all.map((el) => JSON.stringify(el.getBoundingClientRect())));
      const before = await buttons();
      expect(before).toHaveLength(4);
      await tellProblems(page, LONGEST[lang][which]);
      await expect(page.locator('.now p.err')).toBeVisible();
      for (const message of await page.locator('.now p.told, .now p.err').all()) await expect(message).toBeInViewport(whole);
      expect(await buttons()).toEqual(before);
    });
  }
}

// The question being typed stays in sight when a message arrives; without the focus, nothing moves.
for (const height of [274, 540]) {
  test(`the quick panel ${height} pixels high: a message that arrives leaves the question being typed in sight`, async ({ page }) => {
    await page.setViewportSize({ width: 360, height });
    await page.goto('/#/tray');
    await page.getByRole('button', { name: 'Démarrer l’écoute' }).click();
    // The meeting is drawn: it pushes the field down.
    await expect(page.getByRole('button', { name: 'Copier le message' })).toBeVisible();
    const field = page.getByRole('textbox', { name: 'Demande rapide' });
    await field.fill('Question en cours');
    // On the very low screen, the focus alone leaves a few pixels of it under the edge.
    await field.evaluate((el) => el.scrollIntoView({ block: 'nearest' }));
    await expect(field).toBeInViewport(whole);
    await tellProblems(page, LONGEST.fr.both);
    await expect(page.locator('.now p.err')).toBeVisible();
    // Scrolled to the nearest pixel: a fraction of one may stay under the edge.
    await expect(field).toBeInViewport({ ratio: 0.95 });
    await expect(field).toBeFocused();
  });
}

test('the quick panel: a message that arrives scrolls nothing while the question field has no focus', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 540 });
  await page.goto('/#/tray');
  await page.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  await tellProblems(page, LONGEST.fr.both);
  await expect(page.locator('.now p.err')).toBeVisible();
  expect(await page.locator('.middle').evaluate((el) => el.scrollTop)).toBe(0);
  await expect(page.getByRole('textbox', { name: 'Demande rapide' })).not.toBeFocused();
});

test('quick capture on a screen too low for it keeps its field and its button', async ({ page }) => {
  await page.setViewportSize({ width: 440, height: 274 });
  await page.goto('/capture.html');
  await page.getByRole('radio', { name: 'Nouvelle note' }).click();
  await expect(page.getByRole('textbox')).toBeInViewport(whole);
  await expect(page.getByRole('switch', { name: 'Confidentielle' })).toBeInViewport(whole);
  await expect(page.getByRole('button', { name: 'Enregistrer' })).toBeInViewport(whole);
});

test('the first start on a screen too low for it keeps its buttons in sight', async ({ page }) => {
  await page.setViewportSize({ width: 569, height: 298 });
  await page.goto('/#/onboarding');
  const button = (name: string) => page.getByRole('button', { name });
  await expect(button('Passer l’assistant')).toBeInViewport(whole);
  await expect(button('Suivant')).toBeInViewport(whole);
  // The step scrolls beside its list of steps, which does too.
  await page.mouse.move(420, 120);
  await page.mouse.wheel(0, 5000);
  await expect(page.getByRole('switch', { name: /Ouvrir Khairan à l’ouverture de session/ })).toBeInViewport(whole);
  await page.mouse.move(38, 120);
  await page.mouse.wheel(0, 5000);
  await expect(page.getByRole('button', { name: /Relier Khairan/ })).toBeInViewport(whole);
  await button('Suivant').click();
  for (const name of ['Passer l’assistant', 'Précédent', 'Suivant']) await expect(button(name)).toBeInViewport(whole);
  // The steps have only their numbers there, and a tick once they are done: their names show when pointed at.
  await expect(page.locator('.steps').getByTitle('Permissions macOS')).toBeInViewport(whole);
  await expect(page.locator('.steps').getByTitle('Agent IA')).toBeInViewport(whole);
});

// A window of 1200 × 780 whose text is twice as large. Below 680 pixels wide, a list is above what it opens.
for (const [route, item] of [
  ['notes', 'Idées pour la reprise sur erreur'],
  ['meetings', 'Daily CYGNE'],
  ['projects', 'CYGNE'],
]) {
  test(`the list of the ${route} in a small window`, async ({ page }) => {
    await page.setViewportSize({ width: 600, height: 390 });
    await page.goto(`/#/${route}`);
    const pane = page.locator('.listpane');
    const opened = page.locator('.split > section:not(.listpane)');
    const first = pane.getByRole('link', { name: item }).first();
    await expect(first).toBeVisible();
    // With nothing open, it has the window to itself.
    expect((await pane.boundingBox())!.height).toBeGreaterThan(350);
    await expect(opened).toBeHidden();
    // What it opens is in sight below it, and it is still reached.
    await first.click();
    await expect(opened.getByRole('heading').or(opened.getByRole('textbox')).first()).toBeInViewport();
    await first.scrollIntoViewIfNeeded();
    await expect(first).toBeInViewport({ ratio: 0.99 });
    // Nor is any of it drawn over what it opened.
    expect(await pane.evaluate((e) => e.scrollHeight > e.clientHeight + 1 && getComputedStyle(e).overflowY === 'visible')).toBe(false);
  });
}
