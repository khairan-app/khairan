// #1253: a long meeting has one row of links to its parts, which stays in sight and says where one is.
import { expect, test, type Page } from '@playwright/test';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const doc = (page: Page) => detail(page).locator('.detail > .doc');
const outline = (page: Page) => detail(page).getByRole('navigation', { name: 'Sur cette page' });
const current = (page: Page) => outline(page).locator('[aria-current="location"]');

const LINKS = ['Compte rendu', 'Décisions 1', 'Actions 1/3', 'Questions ouvertes', 'Mes notes 2', 'Demandes'];
const WITH_EXTRACTS = [...LINKS.slice(0, 5), 'Extraits', 'Demandes'];

async function open(page: Page, route = '/meetings/daily-cygne', title = 'Daily CYGNE') {
  await page.goto(`/#${route}`);
  await expect(detail(page).getByRole('heading', { level: 1, name: title })).toBeVisible();
}

const names = (page: Page) =>
  outline(page).getByRole('button').evaluateAll((all) => all.map((b) => b.textContent!.replace(/\s+/g, ' ').trim()));

/** Every link on the same line. */
async function oneLine(page: Page) {
  const tops = await outline(page).getByRole('button').evaluateAll((all) => all.map((b) => Math.round(b.getBoundingClientRect().top)));
  expect([...new Set(tops)]).toHaveLength(1);
}

/** Where the heading of a part is, from the bottom edge of the row. */
const below = (page: Page, heading: string) =>
  detail(page).evaluate((root, selector) => {
    const row = root.querySelector('.toc')!.getBoundingClientRect();
    return root.querySelector(selector)!.getBoundingClientRect().top - row.bottom;
  }, heading);

/** Waits until the document has stopped scrolling: the same position over many frames. */
const settled = (page: Page) =>
  doc(page).evaluate(
    (el) =>
      new Promise<void>((done) => {
        let last = el.scrollTop;
        let same = 0;
        const read = () => {
          same = el.scrollTop === last ? same + 1 : 0;
          last = el.scrollTop;
          if (same >= 15) done();
          else requestAnimationFrame(read);
        };
        requestAnimationFrame(read);
      }),
  );

/** The marked link once the scroll is over. Read once: a value only passing by does not count. */
async function marked(page: Page) {
  await settled(page);
  return (await current(page).textContent())!.replace(/\s+/g, ' ').trim();
}

const link = (page: Page, name: string) => outline(page).getByRole('button', { name, exact: true });

/** Scrolls without the row: the heading of a part is brought to the top. */
async function scrollTo(page: Page, selector: string) {
  await detail(page).locator(selector).first().evaluate((el) => el.scrollIntoView({ block: 'start' }));
}

const toTheEnd = (page: Page) => doc(page).evaluate((el) => (el.scrollTop = el.scrollHeight));

const HEADINGS = [
  ['#report-title', 'Compte rendu'],
  ['#rp-dec', 'Décisions 1'],
  ['#rp-act', 'Actions 1/3'],
  ['#report .doc h2', 'Questions ouvertes'],
  ['#notes-title', 'Mes notes 2'],
  ['#extracts-title', 'Extraits'],
] as const;

for (const [width, height] of [[1200, 780], [860, 560]] as const) {
  test.describe(`outline of a meeting at ${width}×${height} (#1253)`, () => {
    test.use({ viewport: { width, height } });

    test('one line, with the parts of this meeting and their counts, that stays in sight', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      await oneLine(page);
      await doc(page).evaluate((el) => (el.scrollTop = el.scrollHeight));
      await expect(outline(page)).toBeInViewport({ ratio: 0.99 });
      // At the end, the last part is the current one, though its heading never reaches the top.
      await expect(current(page)).toHaveText('Demandes');
    });

    test('« En bref » is pushed down by one line of text at most', async ({ page }) => {
      await open(page);
      await expect(outline(page)).toBeVisible();
      const moved = await detail(page).evaluate((root) => {
        const top = () => root.querySelector('.brief')!.getBoundingClientRect().top;
        const line = parseFloat(getComputedStyle(root.querySelector('.brief-body li')!).lineHeight);
        const withRow = top();
        root.querySelector('.toc')!.remove();
        return { by: withRow - top(), line };
      });
      expect(moved.by).toBeGreaterThan(0);
      expect(moved.by).toBeLessThanOrEqual(moved.line);
    });

    test('a link goes to its part, under the row, with the focus, and leaves the address alone', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      const address = page.url();
      for (const [link, heading] of [
        [/^Décisions/, '#rp-dec'],
        [/^Actions/, '#rp-act'],
        [/^Questions ouvertes/, '#report .doc h2'],
        [/^Mes notes/, '#notes-title'],
        [/^Extraits/, '#extracts-title'],
        [/^Compte rendu/, '#report-title'],
      ] as const) {
        const button = outline(page).getByRole('button', { name: link });
        await button.focus();
        await button.press('Enter');
        await expect(current(page)).toHaveText(link);
        // Arrived: just under the row, or as far as the document goes.
        await expect.poll(() => below(page, heading)).toBeGreaterThanOrEqual(0);
        await expect.poll(async () => (await below(page, heading)) < 60 || (await doc(page).evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight < 1))).toBe(true);
        await expect(detail(page).locator(heading).first()).toBeInViewport();
        // The focus is in the part: its heading, or the section it names.
        await expect
          .poll(() =>
            detail(page).evaluate((root, selector) => {
              const at = document.activeElement!;
              const h = root.querySelector(selector)!;
              return at !== document.body && !at.closest('.toc') && (at.contains(h) || h.contains(at));
            }, heading),
          )
          .toBe(true);
      }
      expect(page.url()).toBe(address);
    });

    test('every link is still the marked one once the scroll is over', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      // Down the page, then back up in another order.
      for (const name of [...WITH_EXTRACTS, 'Actions 1/3', 'Extraits', 'Décisions 1', 'Demandes', 'Compte rendu']) {
        await link(page, name).click();
        expect(await marked(page), `after a click on « ${name} »`).toBe(name);
      }
    });

    test('each part is marked while scrolling by hand', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      // « Mes notes » opened, so that the parts after it can reach the top.
      await link(page, 'Mes notes 2').click();
      await settled(page);
      for (const [heading, name] of HEADINGS) {
        await scrollTo(page, heading);
        expect(await marked(page), `at ${heading}`).toBe(name);
      }
      await toTheEnd(page);
      expect(await marked(page), 'at the end').toBe('Demandes');
    });

    test('a link clicked before does not stay marked at the end', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      for (const name of ['Actions 1/3', 'Compte rendu', 'Décisions 1']) {
        await link(page, name).click();
        await settled(page);
        await toTheEnd(page);
        expect(await marked(page), `after « ${name} » then the end`).toBe('Demandes');
      }
      // And with the wheel, from a link whose part is near the end.
      await link(page, 'Extraits').click();
      await settled(page);
      await doc(page).hover();
      await page.mouse.wheel(0, 20_000);
      await settled(page);
      await page.mouse.wheel(0, -20_000);
      await settled(page);
      await page.mouse.wheel(0, 20_000);
      expect(await marked(page)).toBe('Demandes');
    });

    test('« Mes notes », folded, opens', async ({ page }) => {
      await open(page);
      const fold = detail(page).locator('#notes-title').getByRole('button', { name: /^Mes notes/ });
      await expect(fold).toHaveAttribute('aria-expanded', 'false');
      await outline(page).getByRole('button', { name: /^Mes notes/ }).click();
      await expect(fold).toHaveAttribute('aria-expanded', 'true');
      await expect(detail(page).getByRole('textbox', { name: 'Notes de la réunion' })).toBeVisible();
    });

    test('the current part follows the scroll', async ({ page }) => {
      await open(page);
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      const scrollTo = (selector: string) =>
        detail(page).evaluate((root, s) => root.querySelector(s)!.scrollIntoView({ block: 'start' }), selector);
      await scrollTo('#rp-act');
      await expect(current(page)).toHaveText(/^Actions/);
      // A section of the summary without a link of its own counts as the summary.
      await scrollTo('#report .doc h2:nth-of-type(2)');
      await expect(current(page)).toHaveText('Compte rendu');
      await scrollTo('#rp-dec');
      await expect(current(page)).toHaveText(/^Décisions/);
      // The link of the current part is in sight, even when the row scrolls sideways.
      await expect(current(page)).toBeInViewport({ ratio: 0.99 });
    });

    test('the row is there as soon as the page is shown', async ({ page }) => {
      await page.addInitScript(() => {
        const frames: number[] = [];
        (window as unknown as { __frames: number[] }).__frames = frames;
        const read = () => {
          if (document.querySelector('.brief')) frames.push(document.querySelector('.toc')?.querySelectorAll('button').length ?? 0);
          requestAnimationFrame(read);
        };
        requestAnimationFrame(read);
      });
      await open(page);
      await page.waitForTimeout(400);
      const frames = await page.evaluate(() => (window as unknown as { __frames: number[] }).__frames);
      expect(frames.length).toBeGreaterThan(5);
      expect([...new Set(frames)]).toEqual([WITH_EXTRACTS.length]);
    });
  });
}

test.describe('outline of a meeting: parts replaced while the page is open (#1253)', () => {
  test.use({ viewport: { width: 1200, height: 780 } });

  async function ready(page: Page) {
    await open(page);
    await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
  }
  /** The parts of the summary are each marked when scrolled to. */
  async function followed(page: Page) {
    for (const [heading, name] of HEADINGS.slice(1, 4)) {
      await scrollTo(page, heading);
      // Without its count: an older version of the summary shows « Actions » without one.
      expect((await marked(page)).replace(/ [\d/]+$/, ''), `at ${heading}`).toBe(name.replace(/ [\d/]+$/, ''));
    }
  }
  /** Waits until the document has kept its height for longer than the delayed reads take. */
  const grown = (page: Page) =>
    doc(page).evaluate(
      (el) =>
        new Promise<void>((done) => {
          let last = el.scrollHeight;
          let since = performance.now();
          const read = () => {
            if (el.scrollHeight !== last) {
              last = el.scrollHeight;
              since = performance.now();
            }
            if (performance.now() - since > 700) done();
            else requestAnimationFrame(read);
          };
          requestAnimationFrame(read);
        }),
    );
  const version = (page: Page) => detail(page).getByRole('combobox', { name: 'Version du compte rendu' });
  /** Marks the summary's elements, to check later that they were indeed replaced. */
  const stamp = (page: Page) => detail(page).locator('#rp-act').evaluate((el) => el.setAttribute('data-old', ''));

  test('a summary regenerated', async ({ page }) => {
    await ready(page);
    await detail(page).getByRole('button', { name: 'Régénérer', exact: true }).first().click();
    await expect(version(page).locator('option')).toHaveCount(3);
    await followed(page);
  });

  test('another version of the summary chosen, and back', async ({ page }) => {
    await ready(page);
    for (const v of ['1', '2']) {
      await version(page).selectOption(v);
      await expect(version(page)).toHaveValue(v);
      await followed(page);
    }
  });

  test('« Modifier » then cancelled', async ({ page }) => {
    await ready(page);
    await stamp(page);
    await detail(page).getByRole('button', { name: 'Modifier', exact: true }).click();
    await expect(detail(page).locator('#rp-act')).toHaveCount(0);
    await detail(page).getByRole('button', { name: 'Annuler', exact: true }).click();
    await expect(detail(page).locator('#rp-act')).toBeVisible();
    await expect(detail(page).locator('#rp-act[data-old]')).toHaveCount(0);
    await followed(page);
  });

  test('extracts removed, then added', async ({ page }) => {
    // Wide enough for the transcript panel to sit beside the document.
    await page.setViewportSize({ width: 1440, height: 780 });
    await ready(page);
    const dismiss = detail(page).getByRole('button', { name: /^Écarter l’extrait suggéré/ });
    await dismiss.first().click();
    await expect(dismiss).toHaveCount(1);
    await dismiss.click();
    await expect(detail(page).locator('#extracts')).toHaveCount(0);
    await expect.poll(() => names(page)).toEqual(LINKS);

    await detail(page).getByRole('button', { name: 'Transcription', exact: true }).click();
    const panel = detail(page).locator('#transcript-panel');
    await panel.getByRole('button', { name: 'Choisir un passage' }).click();
    // By keyboard, as in extracts.spec.ts.
    await panel.locator('li.seg', { hasText: 'Sur APP-1251, je propose' }).getByRole('checkbox').focus();
    await page.keyboard.press('Space');
    await panel.getByRole('group', { name: 'Nouvel extrait' }).getByRole('button', { name: 'Enregistrer comme extrait' }).click();
    await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
    await panel.getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(panel).toHaveCount(0);

    // The new extract has « Cité dans » read again a moment later: a block arriving above « Extraits »
    // while the page scrolls there would leave the jump short.
    await grown(page);
    await link(page, 'Extraits').click();
    expect(await marked(page)).toBe('Extraits');
  });
});

test.describe('outline of a meeting: restored from the trash (#1253)', () => {
  for (const [width, height] of [[1200, 780], [860, 560]] as const) {
    test(`a long meeting restored from its page has its row at ${width}×${height}`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await open(page);
      await detail(page).getByRole('button', { name: 'Supprimer la réunion' }).click();
      await expect(page).toHaveURL(/#\/meetings$/);
      // Without a reload: the fake backend keeps its trash in memory.
      await page.evaluate(() => (location.hash = '#/meetings/daily-cygne'));
      await expect(detail(page).getByRole('heading', { name: 'Cette réunion est dans la corbeille' })).toBeVisible();
      await expect(outline(page)).toHaveCount(0);
      await detail(page).getByRole('button', { name: 'Restaurer' }).click();
      await expect(detail(page).getByRole('heading', { level: 1, name: 'Daily CYGNE' })).toBeVisible();
      await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
      // And it follows the document, as on a page opened directly.
      await link(page, 'Actions 1/3').click();
      expect(await marked(page)).toBe('Actions 1/3');
      await toTheEnd(page);
      expect(await marked(page)).toBe('Demandes');
    });
  }
});

test.describe('outline of a meeting: only when it helps (#1253)', () => {
  test.use({ viewport: { width: 1200, height: 780 } });

  test('not on a short meeting', async ({ page }) => {
    await open(page, '/meetings/one-on-one-thomas', '1:1 Thomas');
    await page.waitForTimeout(400);
    expect(await doc(page).evaluate((el) => el.scrollHeight / el.clientHeight)).toBeLessThanOrEqual(2);
    await expect(outline(page)).toHaveCount(0);
  });

  test('not while listening', async ({ page }) => {
    await page.setViewportSize({ width: 860, height: 560 });
    await page.goto('/#/live');
    await page.getByRole('button', { name: 'Démarrer l’écoute' }).first().click();
    await expect(page.getByRole('button', { name: 'Arrêter l’écoute' }).first()).toBeVisible();
    await page.getByRole('link', { name: 'Réunions', exact: true }).click();
    await page.locator('main.content').getByRole('link', { name: /Refinement CYGNE/ }).first().click();
    await expect(detail(page).getByRole('heading', { level: 1 })).toBeVisible();
    await page.waitForTimeout(400);
    await expect(outline(page)).toHaveCount(0);
  });

  test('not on a planned meeting', async ({ page }) => {
    await page.setViewportSize({ width: 860, height: 560 });
    await page.goto('/#/meetings');
    await page.locator('main.content').getByRole('button', { name: 'Préparer' }).first().click();
    // Whichever comes first: it depends on the hour.
    await expect(detail(page).getByRole('heading', { level: 1 })).toBeVisible();
    await expect(detail(page).getByRole('textbox', { name: 'Notes de la réunion' })).toBeVisible();
    await page.waitForTimeout(400);
    await expect(outline(page)).toHaveCount(0);
  });

  test('one line beside the transcript, and every link can be reached', async ({ page }) => {
    // Wide enough for the panel to sit beside the document instead of covering it.
    await page.setViewportSize({ width: 1440, height: 780 });
    await open(page);
    await expect.poll(() => names(page)).toEqual(WITH_EXTRACTS);
    await detail(page).getByRole('button', { name: 'Transcription', exact: true }).click();
    await expect(detail(page).locator('#transcript-panel')).toBeVisible();
    await oneLine(page);
    const last = outline(page).getByRole('button', { name: 'Demandes' });
    await last.focus();
    await expect(last).toBeInViewport({ ratio: 0.99 });
  });
});
