// The meeting page as one document (notes first, PR 2): sections instead of tabs, the transcript
// in a side panel, and every old `?tab=` route still opening the right place. Daily CYGNE (mock
// data) has notes, a summary with sources, a request (`req-daily-1`) and a transcript.
import { expect, test, type Locator, type Page } from '@playwright/test';

const DECISION = 'Le batch de stations (APP-1251) passe en pagination par 500, avec reprise sur erreur.';

const detail = (page: Page) => page.getByRole('region', { name: 'Détail de la réunion' });
const panel = (page: Page) => page.locator('#transcript-panel');
const toggle = (page: Page) => detail(page).getByRole('button', { name: 'Transcription', exact: true });
/** A section's heading, by the section's anchor id (`notes`, `report`, `extracts`, `requests`). */
const heading = (page: Page, section: string) => detail(page).locator(`#${section}-title`);
const doc = (page: Page) => detail(page).locator('.detail > .doc');
const scrollTop = (page: Page) => doc(page).evaluate((el) => el.scrollTop);
/** Whether the focus is inside the document (not the panel, not the rest of the app). */
const focusInDoc = (page: Page) => doc(page).evaluate((el) => el.contains(document.activeElement));
/** Waits until the document's height holds still: late content (tags, context line) above the view shifts its scroll. */
async function settled(page: Page) {
  let last = -1;
  await expect
    .poll(async () => {
      const h = await doc(page).evaluate((el) => el.scrollHeight);
      const same = h === last;
      last = h;
      return same;
    }, { intervals: [250] })
    .toBe(true);
}

async function open(page: Page, route = '/meetings/daily-cygne', title: string | RegExp = 'Daily CYGNE') {
  await page.goto(`/#${route}`);
  await expect(detail(page).getByRole('heading', { level: 1, name: title })).toBeVisible();
}

/** Unfolds « Mes notes »: below the summary, a meeting's notes start folded (#1252). */
async function openNotes(page: Page) {
  const fold = heading(page, 'notes').getByRole('button');
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await fold.click();
  await expect(fold).toHaveAttribute('aria-expanded', 'true');
}

/** Opens another meeting first, so the next `open` mounts Daily CYGNE again. */
const elsewhere = (page: Page) => open(page, '/meetings/revue-archi-brindille', /Revue d'architecture/);

/** Waits two animation frames: the panel puts its reading place back over the next two after a toggle. */
const twoFrames = (page: Page) => page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));

/** The id of the Daily CYGNE sentence that contains `text`, read from the open panel. */
async function segmentId(page: Page, text: string): Promise<string> {
  await open(page, '/meetings/daily-cygne?tab=transcript');
  const id = await panel(page).locator('.seg', { hasText: text }).getAttribute('data-segment');
  expect(id).toBeTruthy();
  return id!;
}

test.describe('meeting page as one document', () => {
  test('the page is one document, in order', async ({ page }) => {
    await open(page);
    await expect(detail(page).getByRole('tablist')).toHaveCount(0);
    // The sections' own headings (the summary has headings of its own, « Mes notes » among them).
    await expect(detail(page).locator('section h2[id$="-title"]')).toHaveText(['Compte rendu', /Mes notes\s*2 notes/, 'Extraits', 'Demandes']);
    await expect(detail(page).getByRole('region', { name: 'Mes notes', exact: true })).toBeAttached();
    await expect(detail(page).getByRole('region', { name: 'Compte rendu', exact: true })).toBeAttached();
    await expect(detail(page).getByRole('region', { name: 'Demandes', exact: true })).toBeAttached();
    // The summary, the notes and the requests are all on the page.
    await expect(detail(page).getByRole('region', { name: 'En bref' })).toContainText('APP-1251 bloqué');
    await expect(detail(page).getByRole('textbox', { name: 'Notes de la réunion', includeHidden: true })).toBeAttached();
    await expect(detail(page).locator('article.req').first()).toBeAttached();
    // No transcript is mounted until the panel opens.
    await expect(detail(page).locator('ol.segs')).toHaveCount(0);
    await expect(panel(page)).toHaveCount(0);
  });

  test('each old route opens the right place', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 600 });

    await test.step('?tab=report', async () => {
      await open(page, '/meetings/daily-cygne?tab=report');
      await expect(heading(page, 'report')).toBeInViewport();
      await expect(panel(page)).toHaveCount(0);
    });

    await test.step('?tab=notes', async () => {
      await elsewhere(page);
      await open(page, '/meetings/daily-cygne?tab=notes');
      await expect(heading(page, 'notes')).toBeInViewport();
    });

    await test.step('?tab=transcript&segment=…', async () => {
      const id = await segmentId(page, 'sauf blocage');
      await elsewhere(page);
      await open(page, `/meetings/daily-cygne?tab=transcript&segment=${id}`);
      await expect(panel(page)).toBeVisible();
      const sentence = panel(page).locator(`.seg[data-segment="${id}"]`);
      await expect(sentence).toBeInViewport();
      await expect(sentence).toBeFocused();
    });

    await test.step('?tab=requests&request=req-daily-1', async () => {
      await elsewhere(page);
      await open(page, '/meetings/daily-cygne?tab=requests&request=req-daily-1');
      const card = detail(page).locator('article.req.focused');
      await expect(card).toHaveCount(1);
      await expect(card).toBeInViewport();
      await expect(card).toContainText('37 timeouts');
    });

    await test.step('?tab=bogus', async () => {
      await elsewhere(page);
      await open(page, '/meetings/daily-cygne?tab=bogus');
      await expect(detail(page).getByRole('heading', { level: 1, name: 'Daily CYGNE' })).toBeInViewport();
      await expect.poll(() => doc(page).evaluate((el) => el.scrollTop)).toBe(0);
      await expect(panel(page)).toHaveCount(0);
    });
  });

  test('the Transcription button opens and closes the panel; Back closes it', async ({ page }) => {
    await open(page);
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(toggle(page)).toHaveAttribute('aria-controls', 'transcript-panel');
    await toggle(page).click();
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'true');
    await expect(panel(page)).toBeVisible();
    await expect(page).toHaveURL(/tab=transcript/);
    await expect(panel(page).getByRole('heading', { name: 'Transcription', exact: true })).toBeFocused();
    await expect(panel(page).getByText('Khairan, cherche les erreurs Datadog sur ms-booking depuis hier soir.')).toBeVisible();

    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(panel(page)).toHaveCount(0);
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(toggle(page)).toBeFocused();
    await expect(page).not.toHaveURL(/tab=/);

    await toggle(page).click();
    await expect(panel(page)).toBeVisible();
    await page.goBack();
    await expect(panel(page)).toHaveCount(0);
    await expect(page).toHaveURL(/#\/meetings\/daily-cygne$/);
  });

  test('Back after opening the panel from a section route keeps the document where it is', async ({ page }) => {
    // Over the page (860 px), the document keeps its width, so its scroll must not move;
    // beside it (1440 px), the document reflows, so « Demandes » must stay in view.
    for (const [width, height] of [[860, 700], [1440, 900]]) {
      await page.setViewportSize({ width, height });
      for (const section of ['report', 'notes']) {
        await elsewhere(page);
        await open(page, `/meetings/daily-cygne?tab=${section}`);
        await expect(heading(page, section)).toBeInViewport();
        // The scroll to the section waits for « Extraits » to be read; scrolling away before it
        // would be undone by it.
        await expect(heading(page, 'extracts')).toBeAttached();
        await expect.poll(() => doc(page).evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
        await heading(page, 'requests').scrollIntoViewIfNeeded();
        await expect(heading(page, 'requests')).toBeInViewport();
        // Clicked where it is: a pointer click would first scroll the toggle (top of the page) into view.
        await toggle(page).dispatchEvent('click');
        await expect(panel(page)).toBeVisible();
        const before = await doc(page).evaluate((el) => el.scrollTop);
        await page.goBack();
        await expect(panel(page)).toHaveCount(0);
        // Give a section scroll the time it would take, then check nothing moved.
        await page.waitForTimeout(300);
        // (A few pixels of late content may still settle; a jump to the section is thousands.)
        if (width === 860) expect(Math.abs((await doc(page).evaluate((el) => el.scrollTop)) - before)).toBeLessThan(100);
        await expect(heading(page, 'requests')).toBeInViewport();
        // Not back at the section. (The notes, below the summary, sit next to « Demandes »: both can
        // be in view, and the narrow pass above says the document did not move.)
        if (section === 'report') await expect(heading(page, section)).not.toBeInViewport();
      }
    }
  });

  test('a summary source opens the panel at its sentences', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 700 });
    await open(page, '/meetings/daily-cygne?tab=report');
    // The scroll to « Compte rendu » waits for « Extraits » to be read: let it happen first.
    await expect.poll(() => doc(page).evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    const source = detail(page).getByRole('button', { name: `Voir dans la transcription : ${DECISION}`, exact: true });
    await source.scrollIntoViewIfNeeded();
    await expect(source).toBeInViewport();
    const before = await doc(page).evaluate((el) => el.scrollTop);
    expect(before).toBeGreaterThan(0);
    await source.click();
    const sources = panel(page).locator('li.seg.source');
    await expect(sources).toHaveCount(3);
    await expect(sources.first()).toContainText('Sur APP-1251, je propose');
    await expect(sources.first()).toBeFocused();
    // The document stays where it was.
    await expect(source).toBeInViewport();
    expect(Math.abs((await doc(page).evaluate((el) => el.scrollTop)) - before)).toBeLessThan(80);
  });

  test('Back after « Voir dans la transcription » closes the panel and stays on the meeting', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 700 });
    for (const route of ['/meetings/daily-cygne', '/meetings/daily-cygne?tab=report']) {
      await elsewhere(page);
      await open(page, route);
      // « Extraits » read: a section route has scrolled the document by then.
      await expect(heading(page, 'extracts')).toBeAttached();
      const source = detail(page).getByRole('button', { name: `Voir dans la transcription : ${DECISION}`, exact: true });
      await source.scrollIntoViewIfNeeded();
      await source.click();
      await expect(panel(page)).toBeVisible();
      await expect(page).toHaveURL(/tab=transcript&segment=\d+&sources=\d+/);
      await page.goBack();
      await expect(panel(page)).toHaveCount(0);
      await expect(page).toHaveURL(/#\/meetings\/daily-cygne$/);
    }
  });

  test('Back after opening the transcript from « Extraits » keeps the document where it is', async ({ page }) => {
    // Over the page: the document keeps its width, so its scroll must not move at all.
    await page.setViewportSize({ width: 860, height: 700 });
    const section = detail(page).locator('#extracts');

    /** Opens the transcript from `link`, scrolled into view on the `?tab=report` route, then goes Back. */
    async function openAndBack(link: Locator) {
      await expect(page).toHaveURL(/tab=report/);
      await expect(heading(page, 'extracts')).toBeAttached();
      await expect.poll(() => scrollTop(page)).toBeGreaterThan(0);
      await settled(page);
      await link.scrollIntoViewIfNeeded();
      await expect(link).toBeInViewport();
      const before = await scrollTop(page);
      await link.click();
      await expect(panel(page)).toBeVisible();
      await expect(page).toHaveURL(/tab=transcript&segment=\d+/);
      await page.goBack();
      await expect(panel(page)).toHaveCount(0);
      // Give a section scroll the time it would take, then check nothing moved.
      await page.waitForTimeout(300);
      expect(Math.abs((await scrollTop(page)) - before)).toBeLessThan(5);
      await expect(link).toBeInViewport();
      await expect(page).toHaveURL(/#\/meetings\/daily-cygne$/);
    }

    await test.step('a suggested extract', async () => {
      await open(page, '/meetings/daily-cygne?tab=report');
      await openAndBack(section.locator('a.sugg-open').first());
    });

    await test.step('a kept extract’s title', async () => {
      await section.locator('li.suggestion').first().getByRole('button', { name: /^Garder l’extrait suggéré/ }).click();
      const title = section.getByRole('list', { name: 'Extraits' }).locator('li.extract a.title');
      await expect(title).toHaveCount(1);
      // A notification's route, again, in a new history entry.
      await page.evaluate(() => (location.hash = '#/meetings/daily-cygne?tab=report'));
      await expect(heading(page, 'report')).toBeInViewport();
      await openAndBack(title);
    });
  });

  test('over the page, the covered document is out of reach', async ({ page }) => {
    await page.setViewportSize({ width: 860, height: 700 });
    await open(page);
    await expect(doc(page)).not.toHaveAttribute('inert');
    await toggle(page).click();
    await expect(panel(page)).toBeVisible();
    await expect(doc(page)).toHaveAttribute('inert');
    // Shift+Tab from the panel's first control never lands in the document under it.
    await panel(page).getByRole('button').first().focus();
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press('Shift+Tab');
      expect(await focusInDoc(page)).toBe(false);
    }
    // Beside the document (wide pane), it stays reachable.
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(doc(page)).not.toHaveAttribute('inert');
    await page.setViewportSize({ width: 860, height: 700 });
    await expect(doc(page)).toHaveAttribute('inert');
    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(doc(page)).not.toHaveAttribute('inert');
  });

  test('closing the panel gives the focus back to what opened it', async ({ page }) => {
    for (const [width, height] of [[1600, 900], [860, 700]]) {
      await page.setViewportSize({ width, height });
      await elsewhere(page);
      await open(page);
      await expect(heading(page, 'extracts')).toBeAttached();

      // A summary source.
      const source = detail(page).getByRole('button', { name: `Voir dans la transcription : ${DECISION}`, exact: true });
      await source.scrollIntoViewIfNeeded();
      await source.click();
      await expect(panel(page).locator('li.seg.source').first()).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(panel(page)).toHaveCount(0);
      await expect(source).toBeFocused();

      // A note's time.
      await openNotes(page);
      const at = detail(page).getByRole('button', { name: /^Voir la transcription à \d{2}:\d{2}$/ }).first();
      await at.scrollIntoViewIfNeeded();
      await at.click();
      await expect(panel(page).locator('li.seg', { hasText: 'Dernier point : la mise en production' })).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(panel(page)).toHaveCount(0);
      await expect(at).toBeFocused();

      // The toggle.
      await toggle(page).click();
      await expect(panel(page).getByRole('heading', { name: 'Transcription', exact: true })).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(panel(page)).toHaveCount(0);
      await expect(toggle(page)).toBeFocused();
    }
  });

  test('Escape closes the panel, but cancels a sentence edit first', async ({ page }) => {
    await open(page, '/meetings/daily-cygne?tab=transcript');
    // Pinned by its id: while it is edited, its text is in the field, no longer in the row.
    const id = await panel(page).locator('.seg', { hasText: 'sauf blocage' }).getAttribute('data-segment');
    const row = panel(page).locator(`.seg[data-segment="${id}"]`);
    await row.hover();
    await row.getByRole('button', { name: 'Corriger cette phrase' }).click();
    const field = row.getByRole('textbox');
    await expect(field).toBeFocused();
    await field.press('Escape');
    await expect(row.getByRole('textbox')).toHaveCount(0);
    await expect(panel(page)).toBeVisible();

    const fix = row.getByRole('button', { name: 'Corriger cette phrase' });
    await expect(fix).toBeFocused();
    await fix.press('Escape');
    await expect(panel(page)).toHaveCount(0);
    await expect(page).not.toHaveURL(/tab=/);
  });

  test('a note being typed survives opening the panel', async ({ page }) => {
    await open(page);
    await openNotes(page);
    const first = detail(page).locator('#notes .cm-line').first();
    await first.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' Relancer Malo.');
    await toggle(page).click();
    await expect(panel(page)).toBeVisible();
    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(panel(page)).toHaveCount(0);
    await expect(detail(page).locator('#notes .cm-line').first()).toContainText(/Relancer Malo\.$/);
    // Saved: the meeting opened again shows it.
    await page.getByRole('region', { name: 'Liste des réunions' }).getByRole('link', { name: /Revue d'architecture/ }).click();
    await expect(detail(page).getByRole('heading', { level: 1, name: /Revue d'architecture/ })).toBeVisible();
    await page.getByRole('region', { name: 'Liste des réunions' }).getByRole('link', { name: /Daily CYGNE/ }).click();
    await expect(detail(page).locator('#notes .cm-line').first()).toContainText(/Relancer Malo\.$/);
  });

  test('expand and shrink', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await open(page, '/meetings/daily-cygne?tab=transcript');
    const expand = panel(page).getByRole('button', { name: 'Agrandir la transcription' });
    await expect(expand).toHaveAttribute('aria-pressed', 'false');
    await expect(heading(page, 'extracts')).toBeAttached();
    // The document scrolled down to « Demandes »: shrinking brings it back there.
    await settled(page);
    await heading(page, 'requests').scrollIntoViewIfNeeded();
    await expect(heading(page, 'requests')).toBeInViewport();
    const before = await scrollTop(page);
    expect(before).toBeGreaterThan(0);
    await expand.click();
    await expect(heading(page, 'requests')).toBeHidden();
    const shrink = panel(page).getByRole('button', { name: 'Réduire la transcription' });
    await expect(shrink).toHaveAttribute('aria-pressed', 'true');
    await shrink.click();
    await expect(heading(page, 'requests')).toBeVisible();
    await expect(heading(page, 'requests')).toBeInViewport();
    expect(Math.abs((await scrollTop(page)) - before)).toBeLessThan(5);
  });

  test('expanding and shrinking keep the place read in the panel, not the source', async ({ page }) => {
    // No smooth scroll to the source: the reader's own scroll must come after it.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    // The panel over the page (the tested window, 1200 px with the sidebar), then beside it.
    for (const width of [1200, 1600]) {
      await page.setViewportSize({ width, height: 780 });
      await elsewhere(page);
      await open(page, '/meetings/daily-cygne?tab=report');
      const source = detail(page).getByRole('button', { name: `Voir dans la transcription : ${DECISION}`, exact: true });
      await source.scrollIntoViewIfNeeded();
      await source.click();
      await expect(panel(page).locator('li.seg.source').first()).toBeFocused();
      const body = panel(page).locator('.pbody');
      // The reader scrolls away from the source (it is near the end: back up).
      await body.hover();
      await page.mouse.wheel(0, -600);
      await expect.poll(() => panel(page).locator('li.seg.source').first().evaluate((el) => {
        const box = el.getBoundingClientRect();
        const view = el.closest('.pbody')!.getBoundingClientRect();
        return box.bottom < view.top || box.top > view.bottom;
      })).toBe(true);
      // The first sentence shown at the top of the panel.
      const topSentence = () =>
        body.evaluate((el) => {
          const top = el.getBoundingClientRect().top;
          const seg = [...el.querySelectorAll<HTMLElement>('li.seg')].find((s) => s.getBoundingClientRect().bottom > top + 1);
          return seg?.dataset.segment;
        });
      const before = await topSentence();
      await panel(page).getByRole('button', { name: 'Agrandir la transcription' }).click();
      await expect(panel(page).getByRole('button', { name: 'Réduire la transcription' })).toBeVisible();
      await twoFrames(page);
      expect(await topSentence()).toBe(before);
      await panel(page).getByRole('button', { name: 'Réduire la transcription' }).click();
      await expect(panel(page).getByRole('button', { name: 'Agrandir la transcription' })).toBeVisible();
      await twoFrames(page);
      expect(await topSentence()).toBe(before);
    }
  });

  test('side by side when wide, over the page when narrow', async ({ page }) => {
    // The default window (1440 px) and a wider one: the panel beside the document, which keeps room.
    for (const width of [1440, 1600]) {
      await page.setViewportSize({ width, height: 900 });
      await open(page, '/meetings/daily-cygne?tab=transcript');
      await expect(panel(page)).toBeVisible();
      const p = (await panel(page).boundingBox())!;
      const d = (await doc(page).boundingBox())!;
      expect(d.x + d.width).toBeLessThanOrEqual(p.x + 1);
      expect(d.width).toBeGreaterThanOrEqual(440);
      // Nothing in the narrower document scrolls sideways (the summary's toolbar wraps).
      const regenerate = detail(page).getByRole('button', { name: 'Régénérer' });
      // The summary's context line loads late and may push the toolbar down: scroll again until it holds.
      await expect(async () => {
        await regenerate.scrollIntoViewIfNeeded();
        await expect(regenerate).toBeInViewport({ ratio: 1, timeout: 500 });
      }).toPass({ timeout: 5_000 });
      expect(await doc(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
      await elsewhere(page);
    }

    await page.setViewportSize({ width: 860, height: 700 });
    await open(page, '/meetings/daily-cygne');
    await toggle(page).click();
    await expect(panel(page)).toBeVisible();
    const pn = (await panel(page).boundingBox())!;
    const dn = (await doc(page).boundingBox())!;
    expect(pn.x).toBeLessThan(dn.x + dn.width);
    expect(pn.x + pn.width).toBeGreaterThan(dn.x);
    const close = panel(page).getByRole('button', { name: 'Fermer la transcription' });
    await expect(close).toBeInViewport();
    await close.click();
    await expect(panel(page)).toHaveCount(0);
    await expect(toggle(page)).toBeFocused();
  });

  test('over the page, the panel pauses the audio played from a sentence', async ({ page }) => {
    await page.setViewportSize({ width: 860, height: 700 });
    await open(page, '/meetings/daily-cygne?tab=transcript');
    await expect(panel(page)).toBeVisible();
    const bar = detail(page).getByRole('group', { name: 'Audio de la réunion' });
    await panel(page).getByRole('button', { name: /^Écouter à partir de/ }).first().click();
    const pause = panel(page).getByRole('button', { name: 'Pause', exact: true });
    await expect(pause).toBeVisible();
    // The same player as the page's audio bar.
    await expect(bar.getByRole('button', { name: 'Pause', exact: true })).toBeAttached();
    await expect(panel(page).locator('.ptime')).not.toHaveText('0:00');
    await pause.click();
    await expect(panel(page).getByRole('button', { name: 'Lecture', exact: true })).toBeVisible();
    await expect(bar.getByRole('button', { name: 'Lecture', exact: true })).toBeAttached();
    expect(await detail(page).locator('audio').evaluate((a: HTMLAudioElement) => a.paused)).toBe(true);
    expect(await detail(page).locator('audio').count()).toBe(1);
  });

  test('no play button in the panel without kept audio', async ({ page }) => {
    await open(page, '/meetings/daily-cygne?tab=transcript');
    await expect(panel(page)).toBeVisible();
    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await detail(page).getByRole('group', { name: 'Audio de la réunion' }).getByRole('button', { name: 'Supprimer l’audio' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Supprimer l’audio' }).click();
    await expect(detail(page).getByRole('group', { name: 'Audio de la réunion' })).toHaveCount(0);
    await toggle(page).click();
    await expect(panel(page)).toBeVisible();
    await expect(panel(page).getByRole('button', { name: /^(Lecture|Pause)$/ })).toHaveCount(0);
  });

  test('live meeting: sentences keep arriving in the open panel', async ({ page }) => {
    await page.goto('/#/meetings');
    await expect(page.getByRole('region', { name: 'Liste des réunions' })).toBeVisible();
    const id = await page.evaluate(() => {
      const mock = (window as unknown as { __stenoMock: { startListening(): boolean; live: { meeting: { id: string } | null } } }).__stenoMock;
      mock.startListening();
      return mock.live.meeting!.id;
    });
    await page.goto(`/#/meetings/${id}?tab=transcript`);
    await expect(panel(page)).toBeVisible();
    await heading(page, 'requests').scrollIntoViewIfNeeded();
    await expect(heading(page, 'requests')).toBeInViewport();
    const count = () => panel(page).locator('li.seg').count();
    const before = await count();
    await page.evaluate(() => (window as unknown as { __stenoMock: { say(t: string): boolean } }).__stenoMock.say('Une phrase dite pendant que le document défile.'));
    await expect.poll(count).toBeGreaterThan(before);
    await expect(panel(page).getByText('Une phrase dite pendant que le document défile.')).toBeAttached();
    await expect(heading(page, 'requests')).toBeInViewport();
  });

  test('extracts and suggestions are in the document', async ({ page }) => {
    await open(page);
    // Between « Compte rendu » and « Demandes ».
    await expect(detail(page).locator('section h2[id$="-title"]')).toHaveText(['Compte rendu', /Mes notes\s*2 notes/, 'Extraits', 'Demandes']);
    const section = detail(page).locator('#extracts');
    await expect(section.getByRole('heading', { name: 'Extraits', level: 2, exact: true })).toBeVisible();
    // The summary suggests two passages; none is kept yet.
    const suggested = section.locator('li.suggestion');
    await expect(suggested).toHaveCount(2);
    await expect(section.getByRole('list', { name: 'Extraits' })).toHaveCount(0);
    // No transcript is mounted: they are on the page, not in the panel.
    await expect(panel(page)).toHaveCount(0);

    // « Garder » moves a suggestion to the extracts.
    await suggested.first().getByRole('button', { name: /^Garder l’extrait suggéré/ }).click();
    await expect(suggested).toHaveCount(1);
    const item = section.getByRole('list', { name: 'Extraits' }).locator('li.extract');
    await expect(item).toHaveCount(1);
    await expect(item).toContainText('passe en pagination par 500');

    // Renamed from its menu.
    await item.getByRole('button', { name: /^Actions sur l’extrait/ }).click();
    await page.getByRole('menuitem', { name: 'Renommer…' }).click();
    await page.getByRole('dialog', { name: 'Renommer l’extrait' }).getByRole('textbox').fill('Pagination retenue');
    await page.keyboard.press('Enter');
    await expect(item).toContainText('Pagination retenue');

    // Its title opens the transcript panel at its first sentence.
    await item.getByRole('link', { name: 'Pagination retenue' }).click();
    await expect(panel(page)).toBeVisible();
    await expect(page).toHaveURL(/tab=transcript&segment=/);
    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(panel(page)).toHaveCount(0);

    // Deleted from its menu; the other suggestion is still there.
    await item.getByRole('button', { name: /^Actions sur l’extrait/ }).click();
    await page.getByRole('menuitem', { name: 'Supprimer…' }).click();
    await page.getByRole('dialog', { name: 'Supprimer l’extrait ?' }).getByRole('button', { name: 'Supprimer', exact: true }).click();
    await expect(section.getByRole('list', { name: 'Extraits' })).toHaveCount(0);
    await expect(suggested).toHaveCount(1);

    // Dismissing the last suggestion leaves nothing: the section goes.
    await suggested.first().getByRole('button', { name: /^Écarter l’extrait suggéré/ }).click();
    await expect(detail(page).locator('#extracts')).toHaveCount(0);
  });

  test('an extract made in the panel appears in the section', async ({ page }) => {
    await open(page, '/meetings/daily-cygne?tab=transcript');
    await expect(panel(page)).toBeVisible();
    await expect(detail(page).locator('#extracts').getByRole('list', { name: 'Extraits' })).toHaveCount(0);
    await panel(page).getByRole('button', { name: 'Choisir un passage' }).click();
    // By keyboard, as in extracts.spec.ts: Space ticks, Shift+Space ticks every sentence since the last one.
    await panel(page).locator('li.seg', { hasText: 'Sur APP-1251, je propose' }).getByRole('checkbox').focus();
    await page.keyboard.press('Space');
    await panel(page).locator('li.seg', { hasText: 'Donc décision : pagination par 500' }).getByRole('checkbox').focus();
    await page.keyboard.press('Shift+Space');
    const bar = panel(page).getByRole('group', { name: 'Nouvel extrait' });
    await bar.getByRole('textbox', { name: 'Titre ou commentaire de l’extrait (facultatif)' }).fill('Pagination du batch');
    await bar.getByRole('button', { name: 'Enregistrer comme extrait' }).click();
    await expect(bar).toBeHidden();
    // Without a reload, and the panel is still open.
    const item = detail(page).locator('#extracts').getByRole('list', { name: 'Extraits' }).locator('li.extract');
    await expect(item).toHaveCount(1);
    await expect(item).toContainText('Pagination du batch');
    await expect(panel(page)).toBeVisible();
  });

  test('no Extraits section when there is nothing', async ({ page }) => {
    await elsewhere(page);
    await expect(detail(page).locator('section h2[id$="-title"]')).toHaveText(['Compte rendu', /Mes notes/, 'Demandes']);
    await expect(detail(page).locator('#extracts')).toHaveCount(0);
    await expect(detail(page).getByRole('heading', { name: 'Extraits' })).toHaveCount(0);
  });

  test('a route to « Demandes » is not pushed away by « Extraits » arriving late', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 600 });
    // Another meeting first, then the Extraits answer slowed down: the section arrives well after the page.
    await elsewhere(page);
    await page.evaluate(() => (window as unknown as { __stenoMock: { slow(c: string, ms: number): void } }).__stenoMock.slow('list_extracts', 1200));
    await open(page, '/meetings/daily-cygne?tab=requests&request=req-daily-1');
    await expect(detail(page).locator('#extracts')).toBeVisible();
    const card = detail(page).locator('article.req.focused');
    await expect(card).toHaveCount(1);
    await expect(card).toContainText('37 timeouts');
    await expect(card).toBeInViewport({ ratio: 1 });
    await expect(heading(page, 'requests')).toBeAttached();
  });

  test("a note's time opens the transcript at that moment", async ({ page }) => {
    await open(page);
    await openNotes(page);
    // The first note is at 287 s into the meeting: the first sentence said after it is « Dernier point ».
    const at = detail(page).getByRole('button', { name: /^Voir la transcription à \d{2}:\d{2}$/ }).first();
    await at.click();
    await expect(panel(page)).toBeVisible();
    await expect(page).toHaveURL(/tab=transcript&at=/);
    const sentence = panel(page).locator('li.seg', { hasText: 'Dernier point : la mise en production' });
    await expect(sentence).toBeFocused();
    await expect(sentence).toHaveClass(/flash/);
    // Closing clears the time: opening the panel again starts at the top.
    await panel(page).getByRole('button', { name: 'Fermer la transcription' }).click();
    await expect(page).not.toHaveURL(/at=/);
  });

  test('a note after the last sentence opens the panel at the top', async ({ page }) => {
    // Late in the day, so that the note added now is after the meeting (and its last sentence).
    const late = new Date();
    late.setHours(18, 0, 0, 0);
    await page.clock.install({ time: late });
    await open(page);
    await openNotes(page);
    const timestamps = detail(page).getByRole('button', { name: /^Voir la transcription à \d{2}:\d{2}$/ });
    const before = await timestamps.count();
    const lastLine = detail(page).locator('#notes .cm-line').last();
    await lastLine.click();
    await page.keyboard.type('Une note prise après la réunion.');
    await expect(timestamps).toHaveCount(before + 1);
    const last = timestamps.last();
    await expect(detail(page).locator('#notes .cm-line').last()).toContainText('Une note prise après la réunion.');
    await last.click();
    await expect(panel(page)).toBeVisible();
    await expect(panel(page).locator('li.seg').first()).toBeVisible();
    // The chapters show once both the transcript and its outline are read, which is when the panel
    // would open at a sentence; give that a moment to happen before checking it did not.
    await expect(panel(page).getByRole('navigation', { name: /Chapitres/ })).toBeVisible();
    await page.waitForTimeout(300);
    await expect(panel(page).locator('li.seg.flash')).toHaveCount(0);
    await expect(panel(page).locator('li.seg:focus')).toHaveCount(0);
    expect(await panel(page).locator('.pbody').evaluate((el) => el.scrollTop)).toBe(0);
  });

  test('planned meeting: no Transcription button', async ({ page }) => {
    await page.goto('/#/meetings');
    await expect(page.getByRole('region', { name: 'Liste des réunions' })).toBeVisible();
    await page.getByRole('button', { name: 'Prévoir' }).click();
    const dlg = page.getByRole('dialog', { name: 'Prévoir une réunion' });
    await dlg.getByLabel('Titre de la réunion').fill('Atelier tarifs');
    await dlg.getByRole('button', { name: 'Prévoir' }).click();
    await expect(detail(page).getByRole('heading', { level: 1, name: 'Atelier tarifs' })).toBeVisible();
    await expect(detail(page).getByRole('button', { name: 'Démarrer l’écoute' })).toBeVisible();
    await expect(toggle(page)).toHaveCount(0);
    await expect(heading(page, 'report')).toHaveCount(0);
  });
});
