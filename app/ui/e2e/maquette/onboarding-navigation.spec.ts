// The first-launch assistant at the window's default (1200×780) and minimum (860×560) sizes,
// `app/src-tauri/tauri.conf.json`. Its buttons stay in view on every step and never cover the
// content (#1282); « Passer l’assistant » says what it does and is set apart from « Précédent »
// and « Suivant » (#1281).
import { expect, test, type Locator, type Page } from '@playwright/test';

const DEFAULT = { width: 1200, height: 780 };
const MINIMUM = { width: 860, height: 560 };
// Each platform has its own first step, and so its own height.
const PLATFORMS = ['', 'linux', 'windows'] as const;
const STEPS = 3;
// The three steps, then the optional page behind the last one (#1318).
const SCREENS = STEPS + 1;
/** Clear space, in px, between « Passer l’assistant » and the « Précédent » / « Suivant » group. */
const GAP = 24;

type Box = { x: number; y: number; width: number; height: number };
const box = async (l: Locator): Promise<Box> => (await l.boundingBox())!;

const open = (page: Page, platform: string) => page.goto(platform ? `/?platform=${platform}#/onboarding` : '/#/onboarding');
const leave = (page: Page) => page.getByRole('button', { name: 'Passer l’assistant', exact: true });
const back = (page: Page) => page.getByRole('button', { name: 'Précédent', exact: true });
const forward = (page: Page) => page.getByRole('button', { name: /^(Suivant|Terminer)$/ });
const row = (page: Page) => page.locator('main.pane .nav');
const stepLabel = (page: Page, step: number) => page.getByText(`Étape ${step + 1} sur ${STEPS}`, { exact: true });

const shown = (page: Page, step: number) => (step < STEPS ? stepLabel(page, step) : page.locator('main.pane .label', { hasText: 'Facultatif' }));
async function advance(page: Page, step: number) {
  if (step < STEPS - 1) await forward(page).click();
  else if (step === STEPS - 1) await page.locator('main.pane').getByRole('button', { name: 'Relier Khairan à votre code et à vos outils', exact: true }).click();
}

/** The agents and the connectors load after their step opens: wait until the step stops growing. */
async function settled(page: Page) {
  let previous = -1;
  let same = 0;
  await expect
    .poll(async () => {
      const height = await page.locator('main.pane .inner').evaluate((el) => el.scrollHeight);
      same = height === previous ? same + 1 : 0;
      previous = height;
      return same >= 3;
    })
    .toBe(true);
}

for (const size of [DEFAULT, MINIMUM]) {
  test(`first launch at ${size.width}×${size.height}: « Passer l’assistant » is set apart from « Précédent » and « Suivant » (#1281)`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, '');
    await expect(page.getByRole('heading', { level: 1, name: 'Permissions macOS' })).toBeVisible();
    // The old label, « Passer », did not say that the whole assistant is left.
    await expect(page.getByRole('button', { name: 'Passer', exact: true })).toHaveCount(0);
    // First step: no « Précédent »; « Passer l’assistant » at the start of the row, « Suivant » at its end.
    await expect(back(page)).toHaveCount(0);
    const leaveFirst = await box(leave(page));
    expect(leaveFirst.x + leaveFirst.width + GAP).toBeLessThanOrEqual((await box(forward(page))).x);

    // Other steps: « Passer l’assistant » is still apart, before « Précédent ».
    await forward(page).click();
    await expect(stepLabel(page, 1)).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'Agent IA' })).toBeFocused();
    const leaveLater = await box(leave(page));
    const backBox = await box(back(page));
    expect(leaveLater.x + leaveLater.width + GAP).toBeLessThanOrEqual(backBox.x);
    expect(backBox.x + backBox.width).toBeLessThanOrEqual((await box(forward(page))).x);
  });
}

test('first launch: « Passer l’assistant » leaves the assistant from any step (#1281)', async ({ page }) => {
  await open(page, '');
  await forward(page).click();
  await forward(page).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Mot d’appel' })).toBeFocused();
  await leave(page).click();
  // It does not go on to the next step: the home screen opens, and nothing is announced.
  await expect(page).toHaveURL(/#\/today/);
  await expect(page.getByText('Khairan est prêt.')).toHaveCount(0);
});

for (const size of [DEFAULT, MINIMUM]) {
  for (const platform of PLATFORMS) {
    const name = `${size.width}×${size.height}${platform ? ` (${platform})` : ''}`;

    test(`first launch at ${name}: « Précédent », « Suivant » and « Passer l’assistant » are in view on every step (#1282)`, async ({ page }) => {
      await page.setViewportSize(size);
      await open(page, platform);
      for (let step = 0; step < SCREENS; step++) {
        await expect(shown(page, step)).toBeVisible();
        // Without scrolling: every button of the row is in the window, none clipped by the content.
        const buttons = row(page).getByRole('button');
        expect(await buttons.count(), `step ${step + 1}: buttons in the row`).toBeGreaterThanOrEqual(2);
        for (let i = 0; i < (await buttons.count()); i++) await expect(buttons.nth(i)).toBeInViewport({ ratio: 1 });
        await expect(forward(page)).toBeInViewport({ ratio: 1 });
        await advance(page, step);
      }
    });

    test(`first launch at ${name}: the last item of each step scrolls fully above the buttons (#1282)`, async ({ page }) => {
      await page.setViewportSize(size);
      await open(page, platform);
      for (let step = 0; step < SCREENS; step++) {
        await expect(shown(page, step)).toBeVisible();
        await settled(page);
        // Scrolled as far as the step goes: its last item must end above the row of buttons.
        const last = page.locator('main.pane .inner > *:not(.nav)').last();
        await expect
          .poll(async () => {
            await last.evaluate((el) => el.scrollIntoView({ block: 'end' }));
            const item = await box(last);
            return item.y + item.height <= Math.min((await box(row(page))).y, size.height) + 1;
          }, { message: `step ${step + 1}: last item above the buttons` })
          .toBe(true);
        await advance(page, step);
      }
    });

    test(`first launch at ${name}: keyboard focus is never hidden behind the buttons (#1282)`, async ({ page }) => {
      await page.setViewportSize(size);
      await open(page, platform);
      for (let step = 0; step < SCREENS; step++) {
        await expect(shown(page, step)).toBeVisible();
        await settled(page);
        // Each control of the step gets the focus, which scrolls it into view as Tab does, and
        // must end above the row of buttons. Focused directly, not by Tab presses: the permissions
        // list refreshes while the step is open, and that moves the Tab order around.
        // Rafraîchir is disabled while it runs, so a step can have no enabled control for a moment.
        const controls = page.locator('main.pane .inner').locator('button, input');
        await expect.poll(() => controls.evaluateAll((els) => els.filter((e) => !(e as HTMLButtonElement).disabled).length)).toBeGreaterThan(0);
        const count = await controls.count();
        for (let i = 0; i < count; i++) {
          const focus = await controls.nth(i).evaluate((el) => {
            if (el.closest('.nav') || (el as HTMLButtonElement).disabled) return null;
            (el as HTMLElement).focus();
            return {
              focused: document.activeElement === el,
              shown: el.getClientRects().length > 0,
              bottom: el.getBoundingClientRect().bottom,
              rowTop: document.querySelector('main.pane .nav')?.getBoundingClientRect().top ?? null,
            };
          });
          if (!focus?.shown) continue;
          expect(focus.focused, `step ${step + 1}: control ${i} takes the focus`).toBe(true);
          expect(focus.rowTop, `step ${step + 1}: the row of buttons is on the page`).not.toBeNull();
          expect(focus.bottom, `step ${step + 1}: control ${i} under the buttons`).toBeLessThanOrEqual(focus.rowTop! + 1);
        }
        await advance(page, step);
      }
    });
  }
}

test('first launch: a step opens at its top, even after the previous one was scrolled', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  await open(page, '');
  const area = page.locator('main.pane .scroll-area');
  await settled(page);
  expect(await area.evaluate((el) => ((el.scrollTop = el.scrollHeight), el.scrollTop))).toBeGreaterThan(0);
  await forward(page).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Agent IA' })).toBeFocused();
  await expect.poll(() => area.evaluate((el) => el.scrollTop)).toBe(0);
});
