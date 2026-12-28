// A note copied formatted, as Markdown or by selection, and printed (#1175), against the fake
// backend: what the clipboard holds, what pastes back into a note and what the print view shows.
import { expect, test, webkit, type Page } from '@playwright/test';
import fs from 'node:fs';

const BODY = [
  '## Plan',
  '',
  // Note 1 of the fake backend: its title of now is what leaves.
  'Voir [Carnet des graines](steno:note/1) avant **samedi**.',
  '',
  '- [ ] arroser',
  '',
  '![Plan des bacs](steno:file/ID)',
  '',
  '![Affiche](https://images.example.org/affiche.png)',
].join('\n');

const NOTE_1 = 'Pistes pour la réservation de salles';

const PNG_1X1 = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

type Mock = { createMemo(title: string, body: string): number };

/** Records what reaches the clipboard: the clipboard itself cannot be read back in every browser. */
async function recordClipboard(page: Page) {
  await page.addInitScript(() => {
    const written: Record<string, string>[] = [];
    (window as unknown as { __written: typeof written }).__written = written;
    const write = navigator.clipboard.write.bind(navigator.clipboard);
    navigator.clipboard.write = async (items) => {
      // WebKit refuses a write made once the click's handler has returned (after an `await`).
      const inClick = window.event?.type === 'click';
      const sent = write(items);
      const got: Record<string, string> = { 'in-click': String(inClick) };
      for (const item of items) for (const type of item.types) got[type] = await (await item.getType(type)).text();
      await sent;
      written.push(got);
    };
    const writeText = navigator.clipboard.writeText.bind(navigator.clipboard);
    navigator.clipboard.writeText = async (text) => {
      await writeText(text);
      written.push({ 'text/plain': text });
    };
    // The editor's own copy and cut: what their event leaves on the clipboard.
    for (const type of ['copy', 'cut'] as const)
      document.addEventListener(type, (e) => {
        const data = e.clipboardData!;
        if (data.types.length) written.push(Object.fromEntries([...data.types].map((t) => [t, data.getData(t)])));
      });
    window.print = () => {
      (window as unknown as { __printed: boolean }).__printed = true;
    };
  });
}

const clipboard = (page: Page) =>
  page.evaluate(() => (window as unknown as { __written: Record<string, string>[] }).__written.at(-1) ?? null);

/** A new note holding a title, an attached image and `BODY`. */
async function note(page: Page) {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Atelier de semis', ''));
  await page.goto(`/#/notes/${id}`);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeVisible();
  await page.locator('[data-memo-file-input]').setInputFiles([{ name: 'bacs.png', mimeType: 'image/png', buffer: PNG_1X1 }]);
  await expect(body).toContainText(/steno:file\/\d+|bacs\.png/);
  await body.focus();
  await page.keyboard.press('ControlOrMeta+a');
  const attached = await page.evaluate(() => navigator.userAgent).then(async () => {
    const text = await body.innerText();
    return /steno:file\/(\d+)/.exec(text)?.[1] ?? null;
  });
  expect(attached).not.toBeNull();
  const markdown = BODY.replace('ID', attached!);
  await page.evaluate((text) => {
    const dt = new DataTransfer();
    dt.setData('text/plain', text);
    document.activeElement!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  }, markdown);
  await expect(body).toContainText('[Affiche](https://images.example.org/affiche.png)');
  return { body, markdown };
}

/**
 * Chooses an item of the note's menu with the keyboard: a user gesture as a click is, and headless
 * WebKit on macOS sends none of this app's mouse clicks to their target.
 */
async function menu(page: Page, item: string) {
  await page.getByRole('button', { name: 'Actions sur la note' }).press('Enter');
  await page.getByRole('menuitem', { name: item, exact: true }).press('Enter');
}

function expectFormatted(got: Record<string, string> | null) {
  expect(got).not.toBeNull();
  const html = got!['text/html'];
  expect(html).toContain('<h2>Plan</h2>');
  expect(html).toContain('<strong>samedi</strong>');
  expect(html).toContain('☐ arroser');
  for (const text of [html, got!['text/plain']]) {
    expect(text).toContain(NOTE_1);
    expect(text).toContain('Plan des bacs');
    expect(text).not.toContain('steno:');
    expect(text).not.toContain('base64');
  }
}

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

test('« Copier le texte » copies the note formatted, title first, as it is on screen', async ({ page }) => {
  await recordClipboard(page);
  const { body } = await note(page);
  await body.press('ControlOrMeta+End');
  await page.keyboard.type('\n\ntapé à l’instant');
  await menu(page, 'Copier le texte');
  await expect(page.getByText('Note copiée.')).toBeVisible();
  const got = await clipboard(page);
  expectFormatted(got);
  expect(got!['in-click']).toBe('true');
  expect(got!['text/html']).toMatch(/^<h1>Atelier de semis<\/h1>/);
  expect(got!['text/html']).toContain('tapé à l’instant');
  expect(got!['text/plain']).toMatch(/^Atelier de semis\n\nPlan\n\n/);
});

test('« Copier en Markdown » copies the Markdown the export writes', async ({ page }) => {
  await recordClipboard(page);
  await note(page);
  await menu(page, 'Copier en Markdown');
  await expect(page.getByText('Note copiée.')).toBeVisible();
  const got = await clipboard(page);
  expect(got!['text/html']).toBeUndefined();
  expect(got!['text/plain']).toMatch(/^# Atelier de semis\n/);
  expect(got!['text/plain']).toContain('avant **samedi**');
});

test('a copied selection stays Markdown as plain text, carries formatted HTML and pastes back as typed', async ({ page }) => {
  await recordClipboard(page);
  const { body, markdown } = await note(page);
  await body.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+c');
  await expect.poll(() => clipboard(page)).not.toBeNull();
  const got = (await clipboard(page))!;
  expect(got['text/plain']).toBe(markdown);
  expect(got['text/html']).toContain('<h2>Plan</h2>');
  expect(got['text/html']).toContain('Carnet des graines');
  expect(got['text/html']).not.toContain('steno:');
  expect(got['text/html']).not.toContain('<img');

  // Into another note, through the real clipboard.
  await page.goto('/#/notes/new');
  const other = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(other).toBeFocused();
  await page.keyboard.press('ControlOrMeta+v');
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+c');
  await expect.poll(async () => (await clipboard(page))?.['text/plain']).toBe(markdown);
});

test('a selection inside a code block is copied as code, and nothing selected adds no HTML', async ({ page }) => {
  await recordClipboard(page);
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeFocused();
  await page.evaluate(() => {
    const dt = new DataTransfer();
    dt.setData('text/plain', '```sh\n# pas un titre\n```\nfin');
    document.activeElement!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  });
  await body.locator('.cm-line', { hasText: '# pas un titre' }).click();
  await page.keyboard.press('Home');
  await page.keyboard.press('Shift+End');
  await page.keyboard.press('ControlOrMeta+c');
  await expect.poll(() => clipboard(page)).toEqual({ 'text/plain': '# pas un titre', 'text/html': '<pre><code># pas un titre</code></pre>' });
  await page.keyboard.press('End');
  await page.keyboard.press('ControlOrMeta+c');
  await expect.poll(async () => Object.keys((await clipboard(page))!)).toEqual(['text/plain']);
});

test('printing shows the title, the date and the images, and loads nothing from the internet', async ({ page }) => {
  const remote: string[] = [];
  page.on('request', (r) => {
    if (!r.url().startsWith('http://127.0.0.1') && !r.url().startsWith('data:')) remote.push(r.url());
  });
  await recordClipboard(page);
  await note(page);
  await menu(page, 'Imprimer ou enregistrer en PDF…');
  await expect.poll(() => page.evaluate(() => (window as unknown as { __printed?: boolean }).__printed)).toBe(true);
  await page.emulateMedia({ media: 'print' });
  const doc = page.locator('#print-doc');
  await expect(doc.locator('h1')).toHaveText('Atelier de semis');
  await expect(doc.locator('h2')).toHaveText('Plan');
  await expect(doc.getByRole('img', { name: 'Plan des bacs' })).toBeVisible();
  expect(await doc.locator('img').evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth)).toBe(1);
  await expect(doc).toContainText(NOTE_1);
  await expect(doc).not.toContainText('steno:');
  await expect(page.locator('#app')).toBeHidden();
  expect(remote).toEqual([]);
});

// The macOS app is WebKit, which refuses a clipboard write made after an `await`.
test('in WebKit, both formats reach the clipboard', async ({ baseURL }) => {
  // CI installs Chromium only: there, the check on `in-click` above stands for this one.
  test.skip(!fs.existsSync(webkit.executablePath()), 'Playwright’s WebKit is not installed');
  const browser = await webkit.launch();
  try {
    const context = await browser.newContext({ baseURL, locale: 'fr-FR', permissions: [], viewport: { width: 1440, height: 900 }, reducedMotion: 'reduce' });
    const page = await context.newPage();
    await recordClipboard(page);
    await note(page);
    await menu(page, 'Copier le texte');
    await expect.poll(() => clipboard(page)).not.toBeNull();
    expectFormatted(await clipboard(page));
    await menu(page, 'Copier en Markdown');
    await expect.poll(async () => (await clipboard(page))?.['text/plain']).toMatch(/^# Atelier de semis\n/);
    // The editor's own copy of a selection.
    await page.getByRole('textbox', { name: 'Texte de la note' }).focus();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.press('ControlOrMeta+c');
    await expect.poll(async () => (await clipboard(page))?.['text/html']).toContain('<h2>Plan</h2>');
  } finally {
    await browser.close();
  }
});

test('a selection cutting a reference copies its whole label, a cut copies as a copy does, a huge one stays plain', async ({ page }) => {
  await recordClipboard(page);
  await page.goto('/#/notes/new');
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeFocused();
  const paste = (text: string) =>
    page.evaluate((text) => {
      const dt = new DataTransfer();
      dt.setData('text/plain', text);
      document.activeElement!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
    }, text);
  await paste('Voir [Carnet](steno:note/1)');
  // The cursor is in the reference, which shows as typed: its end is selected.
  for (let i = 0; i < 5; i++) await page.keyboard.press('Shift+ArrowLeft');
  await page.keyboard.press('ControlOrMeta+x');
  await expect.poll(() => clipboard(page)).toEqual({ 'text/plain': 'te/1)', 'text/html': 'Carnet' });
  await expect(body).toHaveText('Voir [Carnet](steno:no');

  await page.keyboard.press('ControlOrMeta+a');
  await paste('Une longue ligne de carnet.\n'.repeat(4_000));
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+c');
  await expect.poll(async () => (await clipboard(page))?.['text/plain'].length).toBe(112_000);
  expect(Object.keys((await clipboard(page))!)).toEqual(['text/plain']);
});

test('on paper, a long code line wraps and a table has borders', async ({ page }) => {
  await recordClipboard(page);
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const body = `| Bac | Graine |\n| --- | --- |\n| 1 | pois |\n\n\`\`\`\n${'arroser les bacs du fond '.repeat(20)}\n\`\`\``;
  const id = await page.evaluate((body) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Bacs', body), body);
  await page.goto(`/#/notes/${id}`);
  await menu(page, 'Imprimer ou enregistrer en PDF…');
  await page.emulateMedia({ media: 'print' });
  const doc = page.locator('#print-doc');
  await expect(doc.locator('pre')).toBeVisible();
  expect(await doc.locator('pre').evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
  await expect(doc.locator('td').first()).toHaveCSS('border-top-style', 'solid');
});

test('on paper, a screenshot is whole on one sheet, a scrolled one stays readable, and paragraphs are apart', async ({ page }) => {
  await recordClipboard(page);
  const { body } = await note(page);
  // As a phone takes them, and as it takes a whole web page.
  const pictures = await page.evaluate(() =>
    [2340, 6000].map((height) => {
      const canvas = document.createElement('canvas');
      canvas.width = 1080;
      canvas.height = height;
      canvas.getContext('2d')!.fillRect(0, 0, 1080, height);
      return canvas.toDataURL('image/png').split(',')[1];
    }),
  );
  await body.press('ControlOrMeta+End');
  await page.keyboard.type('\n\nUn paragraphe.\n\nUn autre.\n\n');
  const files = pictures.map((data, i) => ({ name: ['ecran.png', 'page.png'][i], mimeType: 'image/png', buffer: Buffer.from(data, 'base64') }));
  await page.locator('[data-memo-file-input]').setInputFiles(files);
  await expect(body).toContainText(/ecran\.png[\s\S]*page\.png/);
  await menu(page, 'Imprimer ou enregistrer en PDF…');
  await expect.poll(() => page.evaluate(() => (window as unknown as { __printed?: boolean }).__printed)).toBe(true);
  await page.emulateMedia({ media: 'print' });
  // The width of an A4 sheet between margins of 48 points.
  await page.setViewportSize({ width: 665, height: 900 });
  const doc = page.locator('#print-doc');
  const box = async (name: string) => (await doc.getByRole('img', { name }).boundingBox())!;
  const screen = await box('ecran.png');
  // 22.5 cm: a Letter sheet, as WebKit lays it out, has 23 between those margins.
  expect(screen.height).toBeCloseTo((22.5 / 2.54) * 96, 0);
  expect(screen.width / screen.height).toBeCloseTo(1080 / 2340, 2);
  const scrolled = await box('page.png');
  expect(scrolled.width).toBeCloseTo(665, 0);
  expect(scrolled.height / scrolled.width).toBeCloseTo(6000 / 1080, 2);
  // What follows it starts under it.
  expect(await doc.locator('.long').evaluate((el) => el.getBoundingClientRect().height)).toBeCloseTo(scrolled.height, 0);
  const [one, other] = await Promise.all(['Un paragraphe.', 'Un autre.'].map(async (text) => (await doc.getByText(text, { exact: true }).boundingBox())!));
  expect(other.y - (one.y + one.height)).toBeGreaterThan(5);
});

type Listened = Mock & {
  invokeNow(cmd: string, args: Record<string, unknown>): unknown;
  meetings: { meeting: { id: string; title: string; confidential: boolean } }[];
};

/**
 * A note citing the daily meeting, renamed since, with an extract of it embedded and a task;
 * `secret`: the meeting is then made confidential behind the note's back, which stays public.
 */
async function citingNote(page: Page, secret = false) {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  // The title shows before the fake backend has been loaded.
  await page.waitForFunction(() => '__stenoMock' in window);
  const { id, sentences } = await page.evaluate((secret) => {
    const mock = (window as unknown as { __stenoMock: Listened }).__stenoMock;
    const meetingId = 'daily-cygne';
    const segments = (mock.invokeNow('get_transcript', { id: meetingId }) as { id: number; text: string; private?: boolean; is_echo?: boolean }[])
      .filter((s) => !s.private && !s.is_echo)
      .slice(0, 3);
    const extract = mock.invokeNow('create_extract', { meetingId, segmentIds: segments.map((s) => s.id), title: 'Passage gardé' }) as { id: number };
    const id = mock.createMemo(
      'Suivi',
      `Voir [Ancien titre](steno:meeting/${meetingId}).\n\n![Passage gardé](steno:extract/${extract.id})\n\n- [ ] arroser`,
    );
    const meeting = mock.meetings.find((m) => m.meeting.id === meetingId)!.meeting;
    meeting.title = 'Titre du jour';
    meeting.confidential = secret;
    return { id, sentences: segments.map((s) => s.text) };
  }, secret);
  await page.goto(`/#/notes/${id}`);
  await expect(page.locator('main').getByRole('textbox', { name: 'Texte de la note' })).toBeVisible();
  return sentences;
}

async function printed(page: Page) {
  await menu(page, 'Imprimer ou enregistrer en PDF…');
  await expect.poll(() => page.evaluate(() => (window as unknown as { __printed?: boolean }).__printed)).toBe(true);
  await page.emulateMedia({ media: 'print' });
  return page.locator('#print-doc');
}

test('a copy and a print carry the titles of now and the sentences of an embedded extract', async ({ page }) => {
  await recordClipboard(page);
  const sentences = await citingNote(page);
  await menu(page, 'Copier le texte');
  await expect(page.getByText('Note copiée.')).toBeVisible();
  const got = (await clipboard(page))!;
  expect(got['in-click']).toBe('true');
  expect(got['text/html']).toContain('<blockquote>');
  for (const text of [got['text/html'], got['text/plain']]) {
    expect(text).toContain('Titre du jour');
    expect(text).not.toContain('Ancien titre');
    for (const sentence of sentences) expect(text).toContain(sentence.replace(/&/g, text === got['text/html'] ? '&amp;' : '&'));
    expect(text).not.toContain('steno:');
    // Who spoke, as the core's export names a speaker nobody named.
    expect(text).toMatch(/Intervenant \d+\s: /);
    expect(text).not.toContain('Eux-');
  }
  const doc = await printed(page);
  await expect(doc.locator('blockquote')).toContainText(sentences[0]);
  await expect(doc).toContainText('Titre du jour');
  await expect(doc.locator('li', { hasText: 'arroser' })).toHaveCSS('list-style-type', 'none');
});

test('a public note never gives away what became confidential', async ({ page }) => {
  await recordClipboard(page);
  const sentences = await citingNote(page, true);
  await menu(page, 'Copier le texte');
  await expect(page.getByText('Note copiée.')).toBeVisible();
  const got = (await clipboard(page))!;
  const doc = await printed(page);
  for (const text of [got['text/html'], got['text/plain'], await doc.innerText()]) {
    expect(text).toContain('Ancien titre');
    expect(text).toContain('Passage gardé');
    expect(text).not.toContain('Titre du jour');
    expect(text).not.toContain(sentences[0]);
  }
});

test('nothing is copied when the core cannot read the note', async ({ page }) => {
  await recordClipboard(page);
  await citingNote(page);
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: { fail(cmd: string): void } }).__stenoMock;
    mock.fail('render_memo_copy');
  });
  await menu(page, 'Copier le texte');
  await expect(page.getByText('Copie impossible.')).toBeVisible();
  expect(await clipboard(page)).toBeNull();
});
