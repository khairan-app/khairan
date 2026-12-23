// The window's default (1200×780) and minimum (860×560) sizes, `app/src-tauri/tauri.conf.json`: the
// other specs run at 1440×900, where a panel too narrow for its content does not show.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { layoutDefects } from './layout-audit';

const main = (page: Page) => page.locator('main.content');
const DEFAULT = { width: 1200, height: 780 };
const MINIMUM = { width: 860, height: 560 };

type Box = { x: number; y: number; width: number; height: number };
const box = async (l: Locator): Promise<Box> => (await l.boundingBox())!;
/** Two boxes drawn on top of one another (a shared edge is not an overlap). */
const overlap = (a: Box, b: Box) =>
  Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x) > 1 && Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y) > 1;

for (const size of [DEFAULT, MINIMUM]) {
  test(`project at ${size.width}×${size.height}: the mouse reaches every tab (#1248)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1');
    const tabs = main(page).getByRole('tablist', { name: 'Sections du projet' });
    const settings = tabs.getByRole('tab', { name: 'Réglages', exact: true });
    const next = main(page).getByRole('button', { name: 'Sections suivantes' });
    const previous = main(page).getByRole('button', { name: 'Sections précédentes' });
    await expect(next).toBeVisible();
    await expect(previous).toHaveCount(0);
    // The arrow goes away once the last tab is shown.
    await expect(async () => {
      if (await next.count()) await next.click({ timeout: 1000 });
      await expect(next).toHaveCount(0, { timeout: 500 });
    }).toPass();
    await expect(settings).toBeInViewport({ ratio: 0.99 });
    await settings.click();
    await expect(settings).toHaveAttribute('aria-selected', 'true');
    await expect(previous).toBeVisible();
  });

  test(`project at ${size.width}×${size.height}: the arrow keys do not shift the screen (#1248)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1');
    const tabs = main(page).getByRole('tablist', { name: 'Sections du projet' });
    await tabs.getByRole('tab', { name: /^Réunions/ }).focus();
    for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowRight');
    const settings = tabs.getByRole('tab', { name: 'Réglages', exact: true });
    await expect(settings).toBeFocused();
    await expect(settings).toBeInViewport({ ratio: 0.99 });
    expect(await main(page).evaluate((el) => el.scrollLeft)).toBe(0);
  });

  test(`summary at ${size.width}×${size.height}: the « Exporter » menu shows whole in its panel (#1249)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/meetings');
    await main(page).getByRole('link', { name: /Revue d'architecture/ }).click();
    await main(page).getByRole('button', { name: /^Exporter/ }).last().click();
    const menu = page.getByRole('menu');
    await expect(menu).toBeVisible();
    // `toBeInViewport` takes the panels that clip the menu into account.
    await expect(menu).toBeInViewport({ ratio: 0.99 });
    // The labels are read from their start.
    await expect(menu.getByRole('menuitem', { name: /Imprimer ou enregistrer en PDF/ })).toBeInViewport({ ratio: 0.99 });
  });
}

// The minimum, between the two layouts, the default, and a wide but short window.
for (const [width, height] of [[860, 560], [1000, 700], [1040, 700], [1120, 700], [1200, 780], [1200, 560]] as const) {
  test(`live screen at ${width}×${height}: nothing overlaps and the transcript stays readable (#1250)`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/#/live');
    const live = main(page);
    await live.getByRole('button', { name: 'Démarrer l’écoute' }).click();
    // The longest header: a request still running.
    await expect(live.getByText('1 demande en cours', { exact: true })).toBeVisible({ timeout: 20_000 });

    const parts: Record<string, Locator> = {
      project: live.getByLabel('Projet de la réunion'),
      pending: live.getByText('1 demande en cours', { exact: true }),
      title: live.getByRole('heading', { level: 1 }),
      confidential: live.locator('label.conf'),
      pause: live.getByRole('button', { name: 'Pause', exact: true }),
      context: live.getByRole('button', { name: 'Contexte', exact: true }),
      stop: live.getByRole('button', { name: 'Arrêter l’écoute' }),
      clock: live.locator('time.clock'),
      mute: live.getByRole('button', { name: 'Couper mon micro' }),
      mic: live.getByRole('meter', { name: 'Micro' }),
      call: live.getByRole('meter', { name: 'Teams' }),
      aside: live.getByRole('button', { name: 'Maintenir pour un aparté' }),
      transcript: live.getByRole('region', { name: 'Transcription en direct' }),
      notes: live.getByRole('region', { name: 'Notes de la réunion' }),
      hint: live.getByText(/^Entrée : nouvelle ligne/),
      ask: live.locator('form.ask'),
    };
    const boxes: Record<string, Box> = {};
    for (const [name, part] of Object.entries(parts)) boxes[name] = await box(part);
    const panel = await box(live);
    const names = Object.keys(boxes);
    const problems: string[] = [];
    for (const [i, a] of names.entries()) {
      if (boxes[a].x < panel.x || boxes[a].x + boxes[a].width > panel.x + panel.width + 1) problems.push(`${a} out of the screen`);
      for (const b of names.slice(i + 1)) {
        // The hint is part of the notes.
        if (a === 'notes' && b === 'hint') continue;
        if (overlap(boxes[a], boxes[b])) problems.push(`${a} over ${b}`);
      }
    }
    expect(problems).toEqual([]);
    expect(boxes.pending.height, 'the pending requests on one line').toBeLessThan(28);
    expect(boxes.transcript.width).toBeGreaterThanOrEqual(400);
    expect(boxes.transcript.height).toBeGreaterThanOrEqual(280);

    // The rest of the side panel can be scrolled to.
    const question = live.getByLabel('Demander à Khairan');
    await question.scrollIntoViewIfNeeded();
    await expect(question).toBeInViewport({ ratio: 0.99 });
  });
}

test('live screen at the minimum size: the transcript keeps its share of the screen, the audio reminder comes with the switch (#1250)', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  await page.goto('/#/live');
  const live = main(page);
  await live.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  const transcript = live.getByRole('region', { name: 'Transcription en direct' });
  await expect(transcript).toBeVisible();
  const panel = await box(live);
  // About half of the screen; a little less with the wider fonts of Linux. It was a quarter.
  expect(panel.y + panel.height - (await box(transcript)).y).toBeGreaterThanOrEqual(panel.height * 0.4);

  const reminder = live.getByText(/Informez les participants que la réunion est enregistrée/);
  await expect(reminder).toBeHidden();
  await live.getByRole('switch', { name: /Conserver l’audio de la réunion/ }).check();
  await expect(reminder).toBeVisible();
});

// #1255: the settings list of the sidebar is longer than the sidebar at both sizes. The section in
// use is brought into view when the screen opens, and the list fades where more of it lies beyond.
// The call card at the top of the sidebar comes once the first state is read; the list is shorter
// with it, so the tests wait for it.
const sidebarList = (page: Page) => page.locator('nav#sidebar .nav');
const fade = (l: Locator) => l.evaluate((el) => getComputedStyle(el).maskImage);
for (const size of [DEFAULT, MINIMUM]) {
  test(`settings at ${size.width}×${size.height}: the section in use is in view (#1255)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/settings?section=updates');
    await expect(page.locator('nav#sidebar .live-card.offer')).toBeVisible();
    const current = page.locator('nav#sidebar').getByRole('link', { name: 'Mises à jour', exact: true });
    await expect(current).toHaveAttribute('aria-current', 'page');
    await expect(current).toBeInViewport({ ratio: 0.99 });
  });

  test(`settings at ${size.width}×${size.height}: the sidebar list fades where it goes on (#1255)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/settings?section=agent');
    await expect(page.locator('nav#sidebar .live-card.offer')).toBeVisible();
    const list = sidebarList(page);
    await expect(list.getByRole('link', { name: 'Agent IA', exact: true })).toBeVisible();
    // More below: the bottom edge fades out.
    const atTop = await fade(list);
    expect(atTop, 'a fade at the bottom of the list').not.toBe('none');
    await list.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    // At the end, the bottom no longer fades: the top does.
    await expect.poll(() => fade(list)).not.toBe(atTop);
    expect(await fade(list)).not.toBe('none');
  });
}

// #1251: the project title is never drawn under its buttons, with a long name too. What is checked
// is where the title's text is drawn (its line boxes), which can run past the title's own box.
const LONG_PROJECT = 'Refonte du moteur de réservation et des créneaux partagés';
const drawnLines = (title: Locator) =>
  title.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    return Array.from(range.getClientRects(), (r) => ({ x: r.x, y: r.y, width: r.width, height: r.height }));
  });
async function expectTitleClear(page: Page, title: Locator) {
  const tools = [
    main(page).getByRole('button', { name: 'Démarrer l’écoute', exact: true }),
    main(page).getByRole('button', { name: 'Actions du projet', exact: true }),
  ];
  const toolBoxes = await Promise.all(tools.map(box));
  for (const line of await drawnLines(title)) {
    for (const [i, tb] of toolBoxes.entries()) expect(overlap(line, tb), `the title's text under the button ${i}`).toBe(false);
  }
}
for (const size of [DEFAULT, MINIMUM]) {
  test(`project at ${size.width}×${size.height}: the title is not covered by its buttons (#1251)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1');
    await expect(main(page).getByRole('heading', { level: 1, name: 'CYGNE', exact: true })).toBeVisible();
    await expectTitleClear(page, main(page).getByRole('heading', { level: 1, name: 'CYGNE', exact: true }));
  });

  test(`project with a long name at ${size.width}×${size.height}: the title is not covered by its buttons (#1251)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects');
    await page.getByRole('button', { name: 'Nouveau projet' }).first().click();
    await page.getByRole('dialog').getByLabel('Nom du projet').fill(LONG_PROJECT);
    await page.getByRole('dialog').getByRole('button', { name: 'Créer' }).click();
    const title = main(page).getByRole('heading', { level: 1, name: LONG_PROJECT, exact: true });
    await expect(title).toBeVisible();
    await expectTitleClear(page, title);
  });
}

// #1254: the note beside the list is narrow at the minimum size. The title is read whole, the
// toolbar keeps one line (its less used commands go in a « … » menu, reachable by mouse and keyboard),
// and the text gets most of the height.
for (const size of [DEFAULT, MINIMUM]) {
  test(`note at ${size.width}×${size.height}: the title is read whole and the text gets most of the height (#1254)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/notes/1');
    const note = page.getByRole('region', { name: 'Détail de la note' });
    const title = note.getByRole('textbox', { name: 'Titre de la note' });
    await expect(title).toHaveValue('Pistes pour la réservation de salles');
    // Not cut: the whole text fits the field, which does not scroll.
    expect(await title.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
    const panel = await box(note);
    const text = await box(note.getByRole('textbox', { name: 'Texte de la note' }));
    expect((text.y - panel.y) / panel.height, 'the text starts in the upper part').toBeLessThan(0.4);
    expect(text.height / panel.height, 'the text takes most of the height').toBeGreaterThan(0.5);

    const bar = note.getByRole('toolbar', { name: 'Mise en forme' });
    const barBox = await box(bar);
    for (const b of await bar.getByRole('button').all()) {
      const bb = await box(b);
      expect(bb.x >= barBox.x - 1 && bb.x + bb.width <= barBox.x + barBox.width + 1, 'a button inside the toolbar').toBe(true);
    }
    if (size === MINIMUM) {
      expect(barBox.height, 'the toolbar on one line').toBeLessThan(40);
      expect((await box(title)).height, 'the title wraps onto two lines').toBeGreaterThan(40);
      const more = bar.getByRole('button', { name: 'Autres options de mise en forme' });
      await more.click();
      await page.getByRole('menuitem', { name: 'Liste de cases' }).click();
      await expect(note.getByRole('textbox', { name: 'Texte de la note' })).toContainText('[ ]');
      // Keyboard: the menu opens on its first item, and Escape gives the focus back to its button.
      await more.focus();
      await page.keyboard.press('Enter');
      await expect(page.getByRole('menuitem', { name: 'Barré' })).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(more).toBeFocused();
    }
  });
}

// #1269: every main screen at both sizes, checked for what a user would suffer from (see
// `layout-audit.ts`). French everywhere; English at the minimum size, where a longer label shows
// first. Nothing here depends on the height of a screen or on where the fold is.
type Screen = {
  name: string;
  route: string;
  /** Shown once the screen is loaded; checked in both languages. */
  ready: (page: Page) => Locator;
  /** Puts the screen in the state to check. */
  act?: (page: Page) => Promise<void>;
  /** What to check, when something opened covers the rest. */
  root?: string;
  /** A known defect at the minimum size, too large for #1269: the case is skipped there until fixed. */
  brokenAtMinimum?: string;
};
const content = (page: Page) => page.locator('main.content');
const PROJECT_TABS = ['meetings', 'notes', 'status', 'reports', 'actions', 'decisions', 'extracts', 'context', 'settings'];
const SETTINGS = ['agent', 'repos', 'connectors', 'correlation', 'reports', 'voice', 'audio', 'permissions', 'privacy', 'updates', 'profile', 'import', 'notes-sync'];

const SCREENS: Screen[] = [
  { name: 'home', route: '/today', ready: (p) => content(p).locator('input.tick').first() },
  { name: 'meetings', route: '/meetings', ready: (p) => content(p).locator('a[href="#/meetings/daily-cygne"]') },
  {
    name: 'meeting',
    route: '/meetings/daily-cygne',
    ready: (p) => content(p).locator('header.dhead h1'),
    brokenAtMinimum: 'the action rows of the summary (`meeting/ReportTab.svelte`) do not fit the 272 px panel: their text is set one word per line, the due date and the source links are cut, the summary scrolls sideways',
  },
  {
    name: 'meeting with its transcript',
    route: '/meetings/daily-cygne',
    ready: (p) => content(p).locator('header.dhead h1'),
    act: async (p) => {
      const open = content(p).getByRole('button', { name: /^(Transcription|Transcript)$/ });
      await open.click();
      await expect(open).toHaveAttribute('aria-expanded', 'true');
    },
  },
  { name: 'live, before listening', route: '/live', ready: (p) => content(p).getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }) },
  {
    name: 'live, listening',
    route: '/live',
    ready: (p) => content(p).getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }).click();
      await expect(content(p).locator('form.ask')).toBeVisible();
    },
  },
  { name: 'notes', route: '/notes', ready: (p) => content(p).locator('a[href="#/notes/1"]').first() },
  { name: 'note editor', route: '/notes/1', ready: (p) => content(p).locator('[contenteditable="true"]') },
  { name: 'projects', route: '/projects', ready: (p) => content(p).locator('a[href="#/projects/1"]').first() },
  ...PROJECT_TABS.map((tab): Screen => ({
    name: `project, ${tab} tab`,
    route: `/projects/1?tab=${tab}`,
    ready: (p) => content(p).locator(`#ptab-${tab}[aria-selected="true"]`),
    brokenAtMinimum: {
      actions: 'the owner of an action is drawn over its text and the due date is cut (`ProjectDetail.svelte`, `.list li`)',
      settings: 'the four columns of « Modèles par usage » do not fit: the selects are 40 px wide and the panel scrolls sideways (`ProjectDetail.svelte`, `.tiers`)',
    }[tab],
  })),
  { name: 'actions', route: '/actions', ready: (p) => content(p).locator('#atab-actions') },
  {
    name: 'decisions',
    route: '/actions',
    ready: (p) => content(p).locator('#atab-decisions'),
    act: async (p) => {
      await content(p).locator('#atab-decisions').click();
      await expect(content(p).locator('#atab-decisions')).toHaveAttribute('aria-selected', 'true');
    },
  },
  {
    name: 'search with results',
    route: '/search',
    ready: (p) => content(p).locator('input[data-search]'),
    act: async (p) => {
      await content(p).locator('input[data-search]').fill('pagination');
      await expect(content(p).getByText(/pagination/i).first()).toBeVisible();
    },
  },
  ...SETTINGS.map((section): Screen => ({
    name: `settings, ${section}`,
    route: `/settings?section=${section}`,
    ready: (p) => content(p).locator('h1, h2').first(),
  })),
  // The menus, once opened: nothing of them is cut or covered.
  {
    name: 'export menu of a meeting',
    route: '/meetings/daily-cygne',
    ready: (p) => content(p).locator('header.dhead h1'),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Exporter|Export)/ }).last().click();
      await expect(p.getByRole('menu')).toBeVisible();
    },
    root: '[role="menu"]',
  },
  {
    name: 'menu of a project',
    route: '/projects/1',
    ready: (p) => content(p).getByRole('button', { name: /^(Actions du projet|Project actions)$/ }),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Actions du projet|Project actions)$/ }).click();
      await expect(p.getByRole('menu')).toBeVisible();
    },
    root: '[role="menu"]',
  },
];

function checkScreens(size: typeof DEFAULT) {
  for (const screen of SCREENS) {
    test(`${screen.name}: nothing cut, covered or scrolling sideways (#1269)`, async ({ page }) => {
      test.fixme(size === MINIMUM && !!screen.brokenAtMinimum, screen.brokenAtMinimum);
      await page.setViewportSize(size);
      await page.goto(`/#${screen.route}`);
      await expect(screen.ready(page)).toBeVisible();
      await screen.act?.(page);
      await expectNoDefect(page, screen.root);
    });
  }

  test('first launch, every step: nothing cut, covered or scrolling sideways (#1269)', async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/onboarding');
    const next = page.getByRole('button', { name: /^(Suivant|Terminer|Next|Finish)$/ });
    for (let step = 1; step <= 6; step++) {
      await expect(page.getByText(new RegExp(`^(Étape ${step} sur 6|Step ${step} of 6)$`))).toBeVisible();
      await expectNoDefect(page, 'body', `step ${step}`);
      if (step < 6) await next.click();
    }
  });
}

// Polled: parts of a screen arrive after it, and a toast covers it for a moment.
const expectNoDefect = (page: Page, root?: string, what = 'layout') => expect.poll(() => layoutDefects(page, root), { message: what }).toEqual([]);

for (const [locale, size] of [['fr-FR', DEFAULT], ['fr-FR', MINIMUM], ['en-US', MINIMUM]] as const) {
  test.describe(`layout in ${locale} at ${size.width}×${size.height}`, () => {
    // No view transition: a screen is measured where it stays.
    test.use({ locale, contextOptions: { reducedMotion: 'reduce' } });
    checkScreens(size);
  });
}
