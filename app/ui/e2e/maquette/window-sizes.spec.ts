// The window's default (1200×780) and minimum (860×560) sizes, `app/src-tauri/tauri.conf.json`: the
// other specs run at 1440×900, where a panel too narrow for its content does not show.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { measureLayout, type Measure } from './layout-audit';
import { tellProblems } from './listening-problems';
import { measureTargets } from './target-audit';
import { smallText } from './text-audit';

const main = (page: Page) => page.locator('main.content');
const DEFAULT = { width: 1200, height: 780 };
const MINIMUM = { width: 860, height: 560 };
/** What the default window shows of its page with the zoom at 200 %, or with a large text in Windows' settings. */
const ZOOMED = { width: 600, height: 390 };

type Box = { x: number; y: number; width: number; height: number };
const box = async (l: Locator): Promise<Box> => (await l.boundingBox())!;
/** Two boxes drawn on top of one another (a shared edge is not an overlap). */
const overlap = (a: Box, b: Box) =>
  Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x) > 1 && Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y) > 1;

const PROJECT_TAB_NAMES = [/^Vue d’ensemble$/, /^Réunions/, /^Notes et extraits$/, /^Actions et décisions$/, /^Contexte et réglages$/];

test('project at 1200×780: the five tabs are there, none behind an arrow (#1295)', async ({ page }) => {
  await page.setViewportSize(DEFAULT);
  await page.goto('/#/projects/1');
  const tabs = main(page).getByRole('tablist', { name: 'Sections du projet' });
  await expect(tabs.getByRole('tab')).toHaveText(PROJECT_TAB_NAMES);
  for (const tab of await tabs.getByRole('tab').all()) await expect(tab).toBeInViewport({ ratio: 0.99 });
  await expect(main(page).getByRole('button', { name: /^Sections (précédentes|suivantes)$/ })).toHaveCount(0);
});

for (const size of [DEFAULT, MINIMUM]) {
  test(`project at ${size.width}×${size.height}: the arrow keys reach every tab without shifting the screen (#1248)`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1');
    const tabs = main(page).getByRole('tablist', { name: 'Sections du projet' });
    await tabs.getByRole('tab', { name: /^Vue d’ensemble/ }).focus();
    for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowRight');
    const last = tabs.getByRole('tab', { name: 'Contexte et réglages', exact: true });
    await expect(last).toBeFocused();
    await expect(last).toBeInViewport({ ratio: 0.99 });
    expect(await main(page).evaluate((el) => el.scrollLeft)).toBe(0);
  });
}

test('project at 860×560: the mouse reaches every tab (#1248)', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  await page.goto('/#/projects/1');
  const tabs = main(page).getByRole('tablist', { name: 'Sections du projet' });
  const last = tabs.getByRole('tab', { name: 'Contexte et réglages', exact: true });
  const next = main(page).getByRole('button', { name: 'Sections suivantes' });
  const previous = main(page).getByRole('button', { name: 'Sections précédentes' });
  await expect(next).toBeVisible();
  await expect(previous).toHaveCount(0);
  // The arrow goes away once the last tab is shown.
  await expect(async () => {
    if (await next.count()) await next.click({ timeout: 1000 });
    await expect(next).toHaveCount(0, { timeout: 500 });
  }).toPass();
  await expect(last).toBeInViewport({ ratio: 0.99 });
  await last.click();
  await expect(last).toHaveAttribute('aria-selected', 'true');
  await expect(previous).toBeVisible();
});

for (const size of [DEFAULT, MINIMUM]) {
  test(`project's actions at ${size.width}×${size.height}: every button of the agent's check is in its card`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/projects/1?tab=actions');
    await main(page).getByRole('button', { name: 'Vérifier avec l’agent' }).click();
    const check = main(page).getByRole('group', { name: 'Vérification de l’agent' }).filter({ has: page.getByRole('button', { name: 'Marquer faite' }) }).first();
    await check.scrollIntoViewIfNeeded();
    const card = await box(check);
    for (const button of await check.getByRole('button').all()) {
      const b = await box(button);
      expect(b.x, await button.innerText()).toBeGreaterThanOrEqual(card.x);
      expect(b.x + b.width, await button.innerText()).toBeLessThanOrEqual(card.x + card.width);
    }
  });
}

for (const size of [DEFAULT, MINIMUM]) {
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
      hint: live.getByText(/^Entrée\s: nouvelle ligne/),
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

// The path of a file on Windows has nothing that a line can be cut at, and a company's account makes it long.
for (const size of [DEFAULT, MINIMUM]) {
  test(`an update that failed at ${size.width}×${size.height}: the path of its log is there once, and stays in the card`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/#/settings?section=updates');
    // The fake backend is a file of its own, which may come after the page.
    await page.waitForFunction(() => '__stenoMock' in window);
    const log = 'C:\\Users\\prenom.nomdefamille.DOMAINE\\AppData\\Local\\Khairan\\logs\\update.log';
    const card = page.locator('.card.upd');
    // A cause that the core knows, whose message gives the path, then one that it does not know.
    for (const message of [`Installation en échec : téléchargement impossible. Vérifiez la connexion à Internet, puis réessayez (journal : ${log})`, 'Installation en échec : une raison inattendue']) {
      await page.evaluate(([m, l]) => (window as unknown as { __stenoMock: { setUpdate(p: object): void } }).__stenoMock.setUpdate({ state: 'error', message: m, log_path: l }), [message, log]);
      await expect(card).toContainText(message);
      expect(await card.evaluate((el) => el.scrollWidth - el.clientWidth), message).toBe(0);
      expect((await card.innerText()).split(log).length - 1, message).toBe(1);
    }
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
  // The header's: a project with no meeting offers to start listening in its first tab too.
  const header = main(page).locator('.dhead');
  const tools = [
    header.getByRole('button', { name: 'Démarrer l’écoute', exact: true }),
    header.getByRole('button', { name: 'Actions du projet', exact: true }),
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

// What the checks of every screen below cannot see: text set one or two words per line, and controls
// squeezed to a few pixels, are neither cut nor covered.
test('transcript at the minimum size: a sentence takes the whole width, under its time and speaker', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  await page.goto('/#/meetings/daily-cygne');
  await main(page).getByRole('button', { name: 'Transcription', exact: true }).click();
  const panel = main(page).locator('#transcript-panel');
  // The chapters come after the sentences and push them down.
  await expect(panel.locator('button.toc-item').first()).toBeVisible();
  const row = panel.locator('li.seg:not(.cont)').first();
  await expect(row.locator('button.sp')).toBeVisible();
  // One measure for the whole row, so that nothing moves between its parts.
  const parts = await row.evaluate((el) => {
    const rect = (selector: string) => el.querySelector(selector)!.getBoundingClientRect().toJSON() as Box;
    return { row: el.getBoundingClientRect().width, sentence: rect('p.text'), above: [rect('.ts'), rect('button.sp')] };
  });
  expect(parts.sentence.width, 'the sentence takes the width of its row').toBeGreaterThanOrEqual(parts.row - 1);
  for (const b of parts.above) expect(b.y + b.height, 'above the sentence').toBeLessThanOrEqual(parts.sentence.y + 1);
  // The toolbar scrolls away with the text, and comes back to the keyboard.
  const toggle = panel.getByRole('switch', { name: /Afficher les phrases privées/ });
  await panel.locator('li.seg').last().scrollIntoViewIfNeeded();
  await expect(toggle).not.toBeInViewport();
  await toggle.focus();
  await expect(toggle).toBeInViewport();
});

test('project settings at the minimum size: the choices of each model use are readable', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  await page.goto('/#/projects/1?tab=settings');
  const controls = main(page).locator('.tiers .input');
  await expect(controls).toHaveCount(9);
  for (const control of await controls.all()) expect((await box(control)).width).toBeGreaterThanOrEqual(180);
});

/** What the audits below do not see: words that go out of their button without going over another one. */
async function expectWordsInside(button: Locator) {
  const frame = await box(button);
  for (const r of await drawnLines(button)) {
    const inside = r.x >= frame.x && r.x + r.width <= frame.x + frame.width && r.y >= frame.y && r.y + r.height <= frame.y + frame.height;
    expect(inside, `« ${await button.innerText()} » is inside its button: ${JSON.stringify([r, frame])}`).toBe(true);
  }
}

// A row of choices that has no room for all of them takes two lines, and each keeps its words on one.
for (const lang of ['fr', 'en']) {
  test(`voice settings at the minimum size, in ${lang}: each choice of the sound holds its words`, async ({ page }) => {
    await page.setViewportSize(MINIMUM);
    await open(page, lang === 'en' ? 'en-US' : 'fr-FR', '/settings?section=voice');
    const choices = main(page).getByRole('radiogroup', { name: lang === 'en' ? 'Sound feedback' : 'Retour sonore' }).getByRole('radio');
    await expect(choices).toHaveCount(3);
    for (const choice of await choices.all()) {
      expect(await drawnLines(choice), await choice.innerText()).toHaveLength(1);
      await expectWordsInside(choice);
    }
  });
}

// Wider than the windows whose screens scroll as a whole, and lower than the card: the default window at 156 %.
test('live, before listening, in a low window: the whole card is reached', async ({ page }) => {
  await page.setViewportSize({ width: 768, height: 408 });
  await page.goto('/#/live');
  const start = main(page).getByRole('button', { name: 'Démarrer l’écoute' });
  await expect(start).toBeVisible();
  for (const part of [main(page).locator('.hic'), start, main(page).getByRole('link', { name: 'Voir les réunions passées' })]) {
    await part.scrollIntoViewIfNeeded();
    await expect(part).toBeInViewport({ ratio: 0.99 });
  }
});

// The quick panel is a window of its own, always this wide, that none of the screens below shows.
for (const locale of ['fr-FR', 'en-US']) {
  test(`the quick panel in ${locale}: nothing cut or covered, before and while listening`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 360, height: 540 });
    await open(page, locale, '/tray');
    await expect(page.getByRole('combobox', { name: /^(Projet de la réunion|Meeting’s project)$/ })).toBeVisible();
    await expectNoDefect(page, 'div.tray', 'before listening');
    await page.getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ }).click();
    await expect(page.getByRole('button', { name: /^(Arrêter l’écoute|Stop listening)$/ })).toBeVisible();
    await expectNoDefect(page, 'div.tray', 'while listening');
    for (const button of await page.locator('.now').getByRole('button').all()) await expectWordsInside(button);
    // Both things that can be wrong with the listening, at their longest (#1720).
    await tellProblems(page);
    await expect(page.locator('.now p.err')).toBeVisible();
    await expectNoDefect(page, 'div.tray', 'with problems to tell');
    await expect(page.getByRole('button', { name: /^(Arrêter l’écoute|Stop listening)$/ })).toBeInViewport({ ratio: 1 });
  });
}

// #1269: every main screen at both sizes, checked for what a user would suffer from (see
// `layout-audit.ts`). French everywhere; English at the minimum size, where a longer label shows
// first. Nothing here depends on the height of a screen or on where the fold is.
//
// Most screens fill in after their title shows, so a screen is measured only once what it loads is
// there (`loaded`), no skeleton is left and two measures in a row agree.
type Screen = {
  name: string;
  route: string;
  /** What is only there once the screen is loaded, in both languages. */
  loaded: (page: Page) => Locator[];
  /** Puts the screen in the state to check, before `loaded`. */
  act?: (page: Page) => Promise<void>;
  /** What to check, when something opened covers the rest. */
  root?: string;
};
const content = (page: Page) => page.locator('main.content');
const inContent = (page: Page, ...selectors: string[]) => selectors.map((s) => content(page).locator(s).first());
/** The sidebar gets its recent items, the detected call and the update after the screen shows; a narrow window has no room for the items. */
const sidebar = (page: Page, size: typeof DEFAULT) => ['.live-card', 'a.upd', ...(size === ZOOMED ? [] : ['a.subitem'])].map((s) => page.locator(`nav#sidebar ${s}`).first());
const listen = (page: Page) => content(page).getByRole('button', { name: /^(Démarrer l’écoute|Start listening)$/ });
const meetingPage = (p: Page) => [
  ...inContent(p, 'header.dhead h1', 'a.entry', 'a.sugg-open', '.sl'),
  content(p).getByRole('button', { name: /(Rattacher toute la série|Link the whole series)/ }),
];
const projectPage = (p: Page, tab: string) => inContent(p, '.sugg button', `#ptab-${tab}[aria-selected="true"]`);

// Every tab, and the old addresses of the second sections (#1295).
const PROJECT_TABS: Record<string, { tab: string; loaded: string[] }> = {
  overview: { tab: 'overview', loaded: ['#ppanel form.ask input', '#ppanel a[href^="#/meetings/"]', '#ppanel a[href$="tab=actions"]'] },
  meetings: { tab: 'meetings', loaded: ['#ppanel a.grow'] },
  reports: { tab: 'meetings', loaded: ['#ppanel article.rcard'] },
  notes: { tab: 'notes', loaded: ['#ppanel a.nrow', '#psec-extracts'] },
  extracts: { tab: 'notes', loaded: ['#ppanel a.nrow', '#psec-extracts'] },
  actions: { tab: 'actions', loaded: ['#ppanel input.tick'] },
  decisions: { tab: 'actions', loaded: ['#ppanel input.tick', '#psec-decisions'] },
  context: { tab: 'context', loaded: ['#ppanel textarea', '#ppanel .tiers select'] },
  settings: { tab: 'context', loaded: ['#ppanel textarea', '#ppanel .tiers select'] },
};
// A control of each section.
const SETTINGS: Record<string, string> = {
  agent: 'button.refresh',
  repos: 'textarea.input',
  connectors: 'input.switch',
  correlation: 'input.input',
  reports: 'textarea.input',
  voice: 'input.switch',
  audio: 'input.switch',
  permissions: '.perm-sec button.btn',
  privacy: 'textarea.input',
  updates: 'input.switch',
  profile: 'button.choice',
  import: 'textarea.input',
  'notes-sync': '[data-memo-sync-link] button.btn',
  help: '.inner .links a',
};

/** « Synchronisation » with all it can hold at once, and names too long for one line. */
async function fillSync(page: Page) {
  const device = { type: 'computer', state: 'never', via: null, last_at: null, error: null };
  const status = {
    direct: { on: true, port: 47810, addresses: [{ kind: 'wifi', value: '192.168.1.24' }, { kind: 'tailscale', value: '100.101.102.103' }], error: null },
    devices: [
      { ...device, id: 'telephone', name: 'iPhone de Camille', type: 'phone', state: 'up_to_date', via: 'tailscale' },
      { ...device, id: 'atelier', name: 'Ordinateur portable de Camille, celui de l’atelier du deuxième étage, près de la fenêtre' },
    ],
    space: { service: 'google_drive', dir: '/home/demo/Google Drive/Mon Drive/Documents de la maison/Archives de Camille/Synchronisation', state: 'missing', last_at: null, error: null },
    progress: { done: 340, total: 1200 },
    held: { notes: 25, meetings: 3, projects: 1, folders: 4 },
  };
  await page.evaluate((s) => (window as unknown as { __stenoMock: { setDeviceSync(s: unknown): void } }).__stenoMock.setDeviceSync(s), status);
}

const SCREENS: Screen[] = [
  { name: 'home', route: '/today', loaded: (p) => inContent(p, 'input.tick') },
  { name: 'example meeting', route: '/today/example', loaded: (p) => inContent(p, '.banner button', 'header.dhead h1', '.sl') },
  { name: 'example meeting with its transcript', route: '/today/example?tab=transcript', loaded: (p) => inContent(p, '.banner button', 'button.ts, time.ts', '#transcript-panel li.seg') },
  { name: 'meetings', route: '/meetings', loaded: (p) => inContent(p, 'a[href="#/meetings/daily-cygne"]') },
  {
    name: 'meeting',
    route: '/meetings/daily-cygne',
    loaded: meetingPage,
  },
  {
    name: 'meeting with its transcript',
    route: '/meetings/daily-cygne',
    loaded: (p) => inContent(p, 'button.ts', 'button.toc-item', 'button.cmd', 'button.sp'),
    act: async (p) => {
      const open = content(p).getByRole('button', { name: /^(Transcription|Transcript)$/ });
      await open.click();
      await expect(open).toHaveAttribute('aria-expanded', 'true');
    },
  },
  {
    name: 'meeting transcript, choosing a passage',
    route: '/meetings/daily-cygne',
    loaded: (p) => inContent(p, '.pickbar input', 'input.pick'),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Transcription|Transcript)$/ }).click();
      await content(p).getByRole('button', { name: /^(Choisir un passage|Choose a passage|Pick a passage|Select a passage)$/ }).click();
    },
    root: '#transcript-panel',
  },
  { name: 'live, before listening', route: '/live', loaded: (p) => [listen(p), ...inContent(p, 'a.past', 'select.input')] },
  {
    name: 'live, listening',
    route: '/live',
    loaded: (p) => [...inContent(p, 'form.ask input', '.cm-content', 'li.seg'), p.locator('nav#sidebar a.live-card.rec')],
    act: (p) => listen(p).click(),
  },
  { name: 'notes', route: '/notes', loaded: (p) => inContent(p, 'a.mitem') },
  { name: 'note editor', route: '/notes/1', loaded: (p) => [...inContent(p, 'a.mitem'), content(p).locator('.cm-content .cm-line').filter({ hasText: /\S/ }).first()] },
  { name: 'projects', route: '/projects', loaded: (p) => inContent(p, 'a.pitem', '.sugg button') },
  ...Object.entries(PROJECT_TABS).map(([query, { tab, loaded }]): Screen => ({
    name: `project, ?tab=${query}`,
    route: `/projects/1?tab=${query}`,
    loaded: (p) => [...projectPage(p, tab), ...inContent(p, ...loaded)],
  })),
  { name: 'actions', route: '/actions', loaded: (p) => inContent(p, '#apanel input.tick') },
  {
    name: 'decisions',
    route: '/actions',
    loaded: (p) => inContent(p, '#atab-decisions[aria-selected="true"]', '#apanel a.sl'),
    act: (p) => content(p).locator('#atab-decisions').click(),
  },
  {
    name: 'search with results',
    route: '/search',
    loaded: (p) => inContent(p, 'a.hit', 'select.projsel'),
    act: (p) => content(p).locator('input[data-search]').fill('pagination'),
  },
  // #1298: the past questions, with an answer open.
  {
    name: 'search, past requests',
    route: '/search',
    loaded: (p) => [...inContent(p, 'select.projsel', '.where a'), content(p).locator('article.req .answer').first()],
    act: (p) => content(p).getByRole('button', { name: /(Afficher la réponse|Show answer)/ }).first().click(),
  },
  ...Object.entries(SETTINGS).map(([section, control]): Screen => ({
    name: `settings, ${section}`,
    route: `/settings?section=${section}`,
    // The wake word is checked a moment after its section shows.
    loaded: (p) => inContent(p, `.sbody ${control}`, ...(section === 'voice' ? ['.sbody .checks p'] : [])),
  })),
  {
    name: 'settings, sync with everything on',
    route: '/settings?section=notes-sync',
    loaded: (p) => inContent(p, '[data-sync-notice="held"] li a', '[data-sync-notice="progress"] progress', '[data-device] button', '#sync-space .acts button', '[data-memo-sync-link]'),
    act: async (p) => {
      await fillSync(p);
      await content(p).locator('[data-sync-notice="held"] [aria-expanded]').click();
    },
  },
  {
    name: 'settings, the code that links another computer',
    route: '/settings?section=notes-sync',
    loaded: (p) => inContent(p, '[data-sync-code] .tnum', '[data-memo-sync-link]'),
    act: async (p) => {
      await fillSync(p);
      await content(p).locator('[data-open="code"]').click();
    },
  },
  {
    name: 'settings, the code of another computer refused',
    route: '/settings?section=notes-sync',
    loaded: (p) => inContent(p, '[data-sync-join] [role="alert"]', '[data-memo-sync-link]'),
    act: async (p) => {
      await fillSync(p);
      await content(p).locator('[data-open="join"]').click();
      await content(p).locator('#sync-join-code').fill('bonjour');
      await content(p).locator('[data-sync-join] button[type="submit"]').click();
    },
  },
  // The menus, once opened: nothing of them is cut or covered.
  {
    name: 'meetings with two selected',
    route: '/meetings',
    loaded: (p) => inContent(p, '[role="toolbar"] button.danger'),
    act: async (p) => {
      for (const i of [0, 1]) await content(p).locator('.mlist input[type="checkbox"]').nth(i).check();
    },
  },
  {
    name: 'meetings to add to a project',
    route: '/projects/1?tab=meetings',
    loaded: (p) => [p.locator('dialog[open] .choices label').first()],
    act: (p) => content(p).getByRole('button', { name: /^(Rattacher des réunions…|Add meetings…)$/ }).click(),
    root: 'dialog[open]',
  },
  {
    name: 'export menu of a meeting',
    route: '/meetings/daily-cygne',
    loaded: (p) => [p.getByRole('menuitem').nth(5)],
    act: async (p) => {
      for (const part of meetingPage(p)) await expect(part).toBeVisible();
      await content(p).getByRole('button', { name: /^(Exporter|Export)/ }).last().click();
    },
    root: '[role="menu"]',
  },
  {
    name: 'meeting with a translation shown',
    route: '/meetings/daily-cygne',
    loaded: (p) => inContent(p, 'article.report[lang="en"]', '.seg-ctl button[aria-pressed="true"]'),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Traduire…|Translate…)$/ }).click();
      await p.getByRole('menuitem', { name: /^(Anglais|English)$/ }).click();
      await content(p).locator('.seg-ctl').getByRole('button', { name: /^(Anglais|English)$/ }).click();
    },
  },
  {
    name: 'meetings trash',
    route: '/meetings/daily-cygne',
    loaded: (p) => inContent(p, '[data-trashed-meeting] button'),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Supprimer la réunion|Delete meeting)$/ }).click();
      // The message of the deletion goes first: it covers the foot of the list until it is closed.
      await p.getByRole('button', { name: /^(Fermer le message|Dismiss message)$/ }).click();
      await content(p).locator('a[data-meetings-trash-link]').click();
    },
  },
  // #1322: the next steps of a project with no meeting.
  {
    name: 'project with no meeting',
    route: '/projects',
    loaded: (p) => inContent(p, '[data-project-start] a.btn', '[data-project-start] button.ghost'),
    act: async (p) => {
      await content(p).getByRole('button', { name: /^(Nouveau projet|New project)$/ }).first().click();
      await p.getByRole('dialog').getByRole('textbox').fill('Atlas');
      await p.getByRole('dialog').getByRole('button', { name: /^(Créer|Create)$/ }).click();
    },
  },
  {
    name: 'menu of a project',
    route: '/projects/1',
    loaded: (p) => [p.getByRole('menuitem').nth(5)],
    act: (p) => content(p).getByRole('button', { name: /^(Actions du projet|Project actions)$/ }).click(),
    root: '[role="menu"]',
  },
];

/** What each step of the first launch loads, then its optional page (#1318). */
const STEPS: ((page: Page) => Locator)[] = [
  (p) => p.getByRole('button', { name: /^(Autoriser|Allow)$/ }).first(),
  (p) => p.getByRole('button', { name: /^(Tester l’agent|Test agent)$/ }),
  (p) => p.locator('#ob-wake-checks p').first(),
];
const EXTRAS = /^(Relier Khairan à votre code et à vos outils|Connect Khairan to your code and your tools)$/;

/**
 * The fake backend's settings say French, whatever the browser's language: English is chosen in the
 * settings, as a user would, then the screen is loaded again.
 */
async function open(page: Page, locale: string, route: string) {
  if (locale === 'en-US') {
    await page.goto('/#/settings?section=profile');
    await page.getByLabel('Langue').selectOption('en');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    // Reloading before the save has landed would lose it.
    await expect(page.locator('[data-save-status]')).toHaveText('Saved');
    await page.goto(`/#${route}`);
    await page.reload();
  } else await page.goto(`/#${route}`);
  await expect(page.locator('html')).toHaveAttribute('lang', locale.slice(0, 2));
}

function checkScreens(locale: string, size: typeof DEFAULT) {
  for (const screen of SCREENS) {
    test(`${screen.name}: nothing cut, covered or scrolling sideways (#1269)`, async ({ page }) => {
      // The fake backend's meetings have fixed hours: before 9:30, its project has no last meeting.
      await page.clock.install({ time: new Date('2026-11-26T11:40:00+01:00') });
      await page.setViewportSize(size);
      await open(page, locale, screen.route);
      // The language on screen, and not only the one declared.
      await expect(page.locator('nav#sidebar').getByRole('link', { name: locale === 'en-US' ? 'Meetings' : 'Réunions', exact: true })).toBeVisible();
      await screen.act?.(page);
      for (const part of [...sidebar(page, size), ...screen.loaded(page)]) await expect(part).toBeVisible();
      await expectNoDefect(page, screen.root);
      expect(await smallText(page, screen.root), 'text under 12 px (#1264)').toEqual([]);
      // #1263: every control can be hit on 24×24 px. It scrolls, so it comes last.
      expect(await measureTargets(page, screen.root)).toEqual([]);
    });
  }

  test('first launch, every step: nothing cut, covered or scrolling sideways (#1269)', async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, locale, '/onboarding');
    const next = page.getByRole('button', { name: locale === 'en-US' ? /^(Next|Finish)$/ : /^(Suivant|Terminer)$/ });
    for (const [i, loaded] of STEPS.entries()) {
      await expect(page.getByText(new RegExp(`^(Étape ${i + 1} sur 3|Step ${i + 1} of 3)$`))).toBeVisible();
      await expect(loaded(page)).toBeVisible();
      await expectNoDefect(page, 'body', `step ${i + 1}`);
      expect(await smallText(page), `step ${i + 1}: text under 12 px (#1264)`).toEqual([]);
      expect(await measureTargets(page), `step ${i + 1}`).toEqual([]);
      if (i < STEPS.length - 1) await next.click();
    }
    await page.locator('main.pane').getByRole('button', { name: EXTRAS }).click();
    // Folders and connectors both loaded.
    await expect(page.getByRole('button', { name: /ms-booking/ })).toBeVisible();
    await expect(page.locator('main.pane input.switch').first()).toBeVisible();
    await expectNoDefect(page, 'body', 'optional page');
    expect(await smallText(page), 'optional page: text under 12 px (#1264)').toEqual([]);
    expect(await measureTargets(page), 'optional page').toEqual([]);
  });
}

/**
 * Passes once the screen is settled (no skeleton, two measures in a row that saw the same elements
 * and controls) and has no defect: an empty list from a screen still loading is not accepted.
 */
async function expectNoDefect(page: Page, root?: string, what = 'layout') {
  let last: Measure | undefined;
  const seen = (m: Measure) => JSON.stringify([m.elements, m.controls, m.defects]);
  await expect
    .poll(
      async () => {
        const before = last;
        last = await measureLayout(page, root);
        if (last.loading) return ['still loading: a skeleton or a busy block is on the screen'];
        if (!before || seen(before) !== seen(last)) return ['not settled: two measures in a row differ'];
        return last.defects;
      },
      { message: what, intervals: [250] },
    )
    .toEqual([]);
  test.info().annotations.push({ type: 'controls audited', description: `${what}: ${last!.controls.length}` });
}

for (const [locale, size] of [['fr-FR', DEFAULT], ['fr-FR', MINIMUM], ['en-US', MINIMUM], ['fr-FR', ZOOMED]] as const) {
  test.describe(`layout in ${locale} at ${size.width}×${size.height}`, () => {
    // No view transition: a screen is measured where it stays.
    test.use({ locale, contextOptions: { reducedMotion: 'reduce' } });
    checkScreens(locale, size);
  });
}
