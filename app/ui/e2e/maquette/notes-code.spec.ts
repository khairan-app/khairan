// Code blocks in a note (#1177), against the fake backend (mock.ts): a block naming a language is
// coloured, its grammar loaded from the app itself the first time a note needs it, and nothing is
// ever fetched from elsewhere; a block without a known language stays in one colour; « Copier »
// copies the block's code.
import { expect, test, type Page } from '@playwright/test';

type Mock = { createMemo(title: string, body: string): number; memoBody(id: number): string };

const BODY = [
  'Le script du potager.',
  '',
  '```rust',
  'fn semer(bac: u32) -> bool {',
  '    // le matin',
  '    let graines = "radis";',
  '    bac > 2',
  '}',
  '```',
  '',
  '```',
  'fn sans_langue() {}',
  '```',
  '',
  '```klingon',
  'fn inconnue() {}',
  '```',
].join('\n');

async function openNote(page: Page, body: string): Promise<number> {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const id = await page.evaluate(
    ([b]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.createMemo('Script du potager', b),
    [body],
  );
  await page.goto(`/#/notes/${id}`);
  await expect(page.locator('main').getByRole('textbox', { name: 'Texte de la note' })).toContainText('fn semer');
  return id;
}

/** The colour `value` (a CSS colour or `var(--token)`) computes to in the page. */
const computed = (page: Page, value: string) =>
  page.evaluate((v) => {
    const probe = document.createElement('span');
    probe.style.color = v;
    document.body.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  }, value);

/** The colour of each token (`span`) of the line holding `text`, and of the line itself. */
const lineColours = (page: Page, text: string) =>
  page
    .locator('main .cm-line', { hasText: text })
    .evaluate((line) => ({
      line: getComputedStyle(line).color,
      tokens: Object.fromEntries([...line.querySelectorAll('span')].map((s) => [s.textContent, getComputedStyle(s).color])),
    }));

test('a rust block is coloured, its grammar loaded from the app only when a note needs it', async ({ page, context }) => {
  const requests: string[] = [];
  const outside: string[] = [];
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await context.route('**/*', (route) => {
    const url = route.request().url();
    requests.push(url);
    if (new URL(url).origin === origin) return route.continue();
    outside.push(url);
    return route.abort();
  });

  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  // Without a code block, no grammar is loaded.
  const rustChunk = /\/assets\/rust-[\w-]+\.js$/;
  expect(requests.filter((u) => rustChunk.test(u))).toEqual([]);

  await openNote(page, BODY);
  const keyword = await computed(page, 'var(--code-keyword)');
  await expect.poll(async () => (await lineColours(page, 'fn semer')).tokens['fn']).toBe(keyword);
  const semer = await lineColours(page, 'fn semer');
  expect(keyword).not.toBe(semer.line);
  expect((await lineColours(page, 'le matin')).tokens['// le matin']).toBe(await computed(page, 'var(--code-comment)'));
  expect((await lineColours(page, 'let graines')).tokens['"radis"']).toBe(await computed(page, 'var(--code-string)'));
  expect(requests.filter((u) => rustChunk.test(u))).toHaveLength(1);

  // The dark appearance has its own colours.
  await page.emulateMedia({ colorScheme: 'dark' });
  const dark = await computed(page, 'var(--code-keyword)');
  expect(dark).not.toBe(keyword);
  await expect.poll(async () => (await lineColours(page, 'fn semer')).tokens['fn']).toBe(dark);

  // Nothing was asked from outside the app.
  expect(outside).toEqual([]);
});

test('a block without a language, or with an unknown one, stays in one colour', async ({ page }) => {
  await openNote(page, BODY);
  // Once the rust block is coloured, the parse of the note is done.
  const keyword = await computed(page, 'var(--code-keyword)');
  await expect.poll(async () => (await lineColours(page, 'fn semer')).tokens['fn']).toBe(keyword);
  for (const text of ['fn sans_langue', 'fn inconnue']) {
    const { line, tokens } = await lineColours(page, text);
    expect(Object.values(tokens).filter((c) => c !== line), text).toEqual([]);
  }
});

test('« Copier » copies the code of its block and leaves the note as it was', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const id = await openNote(page, BODY);
  const body = page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
  const buttons = body.getByRole('button', { name: 'Copier le code', exact: true });
  await expect(buttons).toHaveCount(3);
  await buttons.first().click();
  await expect(page.getByText('Code copié.', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    'fn semer(bac: u32) -> bool {\n    // le matin\n    let graines = "radis";\n    bac > 2\n}',
  );
  await buttons.nth(1).click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('fn sans_langue() {}');
  // The note's text is untouched (exports keep the source as written).
  expect(await page.evaluate((i) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(i), id)).toBe(BODY);
});
