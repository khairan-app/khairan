// Notes performance (issue #1111), against the fake backend (mock.ts): with 5,000 notes and one
// 1 MiB note, typing in the big note stays smooth and each save costs one small call. The big note
// is tried on many short lines and on a single line, where a scan of the whole line would show,
// and as one tight list, one checklist and one fenced code block, without blank lines (#1147), and as
// hundreds of coloured code blocks (#1177).
//
// A shared runner can stop the page for a moment whatever the editor does (seen on GitHub's: one
// task of 52 ms and one of 58 ms in 838 typings, the longest otherwise well under the budget). So
// when a time budget is passed, the same text is typed again in a freshly loaded page, and the test
// fails only if that budget is passed again: what the editor does on a key, on a save or once per
// page comes back. What this can no longer see is a cost of the editor that does not come back on
// every load, such as a garbage collection or a race that makes a long task only some of the time;
// the first typing's numbers stay in the CI logs. Calls and the saved text are checked every time.
import { expect, test, type Page } from '@playwright/test';

// MEMO_SAVE_MAX_WAIT_MS in src/lib/memos.ts: the longest a save waits while typing goes on.
const MEMO_SAVE_MAX_WAIT_MS = 5_000;

type Mock = {
  seedMemos(n: number, opts?: { bigBytes?: number; bigSingleLine?: boolean }): { bigId: number | null };
  resetCounts(): void;
  responseBytes(): number;
  callCount(cmd: string): number;
  memoBody(id: number): string;
  createMemo(title: string, body: string): number;
};
type Perf = { long: number[]; keyDelays: number[] };

// 200 made-up characters, with nothing that opens a menu (`/`, `[[`, `@`).
const TYPED = (
  'Arroser les bacs du fond avant midi, puis ranger la cabane et noter les graines qui manquent. ' +
  'Prevoir un atelier de semis samedi prochain avec les voisins du quartier et un gouter partage.'
).padEnd(200, ' ');

const BIG_BYTES = 1_048_576;
/** p95 of 200 keys under 16 ms: at most this many keydowns wait 16 ms or more. */
const MAX_WAITING_KEYS = 10;
/** Code lines in each block of `codeBlocks`. */
const BLOCK_LINES = 18;

/**
 * A 1 MiB note of about 700 ```rust blocks, one after the other without blank lines, each a function
 * of BLOCK_LINES lines holding sentences numbered as the mock's big note's are, ended by a line of
 * text up to the megabyte.
 */
function codeBlocks(): string {
  const blocks: string[] = [];
  let size = 0;
  for (let k = 0, b = 0; ; b++) {
    const lines = ['```rust', `fn releve_${String(b).padStart(4, '0')}(bac: u32) -> bool {`];
    for (let i = 0; i < BLOCK_LINES; i++, k++) {
      const sentence = `Releve ${String(k).padStart(5, '0')} du grand carnet : arrosage, semis et outils.`;
      lines.push(k % 2 ? `    let r${k} = "${sentence}";` : `    // ${sentence}`);
    }
    lines.push('    bac > 2', '}', '```');
    const block = lines.join('\n');
    if (size + block.length + 1 > BIG_BYTES - 100) break;
    blocks.push(block);
    size += block.length + 1;
  }
  return `${blocks.join('\n')}\nFin du carnet `.padEnd(BIG_BYTES, '.');
}

/**
 * A 1 MiB note (ASCII, so characters are bytes) without blank lines, of sentences numbered as the
 * mock's big note is: one tight list, one checklist, one fenced code block, or many rust blocks.
 */
function bigBody(kind: 'list' | 'checklist' | 'fence' | 'blocks'): string {
  if (kind === 'blocks') return codeBlocks();
  const lines: string[] = [];
  for (let k = 0, size = 0; size < BIG_BYTES; k++) {
    const sentence = `Releve ${String(k).padStart(5, '0')} du grand carnet : arrosage, semis et outils du jardin partage.`;
    const marker = kind === 'list' ? '- ' : kind === 'checklist' ? `- [${k % 3 ? ' ' : 'x'}] ` : '// ';
    size += lines[lines.push(marker + sentence) - 1].length + 1;
  }
  if (kind !== 'fence') return lines.join('\n').slice(0, BIG_BYTES);
  const close = '\n```';
  return `\`\`\`\n${lines.join('\n')}`.slice(0, BIG_BYTES - close.length) + close;
}

/** The mock's big note on many lines or on one (`kind` null), or `bigBody(kind)`. */
const SHAPES = [
  { name: 'on many lines', single: false, kind: null },
  { name: 'on a single line', single: true, kind: null },
  { name: 'as one tight list', single: false, kind: 'list' },
  { name: 'as one checklist', single: false, kind: 'checklist' },
  { name: 'as one fenced code block', single: false, kind: 'fence' },
  { name: 'as hundreds of rust code blocks', single: false, kind: 'blocks' },
] as const;

type Shape = (typeof SHAPES)[number];

/**
 * Loads the app, opens a 1 MiB note of this shape among 5,000 and types TYPED in it. Checks the
 * calls and the saved text, and returns what the time budgets are about.
 */
async function typeInBigNote(page: Page, big: Shape, middle: boolean, shape: string) {
  await page.goto('/#/notes');
  const main = page.locator('main');
  await expect(main.getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
  const bigId = await page.evaluate(
    ([single, body]) => {
      const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
      if (body === null) return mock.seedMemos(5000, { bigBytes: 1_048_576, bigSingleLine: single }).bigId;
      mock.seedMemos(5000);
      return mock.createMemo('Grand carnet du jardin', body);
    },
    [big.single, big.kind === null ? null : bigBody(big.kind)] as const,
  );
  expect(bigId).not.toBeNull();
  await page.goto(`/#/notes/${bigId}`);
  const body = main.getByRole('textbox', { name: 'Texte de la note' });
  await expect(body).toBeVisible();
  await expect(body).toContainText('Releve 00000 du grand carnet');
  if (middle) {
    // Halfway down the note, at the end of the (visual) line in the middle of the editor.
    const scroller = main.locator('.cm-scroller');
    await scroller.evaluate((el) => (el.scrollTop = el.scrollHeight / 2));
    // About 13,600 sentences in all: the middle ones are shown.
    await expect(body).toContainText(/Releve 0(?:5|6|7|8)\d{3} du grand carnet/);
    if (big.kind === 'blocks') {
      // On the first line of a block's function, so the text selected below stays in its block.
      await body.locator('.cm-line', { hasText: /^fn releve_\d{4}/ }).nth(1).click();
    } else {
      const box = (await scroller.boundingBox())!;
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    }
  } else {
    // At the end of the first (visual) line: on a single line, that is inside the megabyte. In
    // the fence, of its first line of code, not of the opening fence.
    await body.locator('.cm-line').nth(big.kind === 'fence' || big.kind === 'blocks' ? 1 : 0).click();
  }
  await page.keyboard.press('End');
  // The note is already at the core's limit (1 MiB): the text typed replaces as many characters,
  // so the save is accepted.
  for (let i = 0; i < TYPED.length; i++) await page.keyboard.press('Shift+ArrowRight');
  // Let the navigation's loads, the first references' resolution and the background parse of the
  // note (a few slices of 8 ms) finish before measuring.
  await page.waitForTimeout(1_000);
  await page.evaluate(() => new Promise((done) => requestIdleCallback(() => done(null), { timeout: 2_000 })));

  await page.evaluate(() => {
    const perf: Perf = { long: [], keyDelays: [] };
    (window as unknown as { __perf: Perf }).__perf = perf;
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) perf.long.push(e.duration);
    }).observe({ type: 'longtask' });
    new PerformanceObserver((list) => {
      for (const e of list.getEntries() as PerformanceEventTiming[])
        if (e.name === 'keydown') perf.keyDelays.push(e.processingStart - e.startTime);
    }).observe({ type: 'event', durationThreshold: 16 } as PerformanceObserverInit);
  });
  await page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.resetCounts());

  const typingStart = Date.now();
  await page.keyboard.type(TYPED, { delay: 15 });
  const typingMs = Date.now() - typingStart;
  // The whole text typed reaches the note (a save waits at most MEMO_SAVE_MAX_WAIT_MS while
  // typing goes on, so a slow machine saves once more on the way).
  await expect
    .poll(
      () =>
        page.evaluate(
          ([id, typed]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(id).includes(typed),
          [bigId!, TYPED] as const,
        ),
      { timeout: 10_000 },
    )
    .toBe(true);
  // Any call the save would bring after it.
  await page.waitForTimeout(500);

  const perf = await page.evaluate(() => (window as unknown as { __perf: Perf }).__perf);
  const counts = await page.evaluate(() => {
    const m = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    return {
      update: m.callCount('update_memo'),
      get: m.callCount('get_memo'),
      lists: m.callCount('list_memo_summaries') + m.callCount('list_memos') + m.callCount('list_tags'),
      bytes: m.responseBytes(),
      resolve: m.callCount('resolve_links'),
    };
  });
  // Measured numbers, for the record (CI logs).
  console.log(
    `[notes-perf ${shape}] long tasks: ${JSON.stringify(perf.long.map(Math.round))}; ` +
      `keydowns of 16 ms or more: ${perf.keyDelays.length}, waiting 16 ms or more: ${perf.keyDelays.filter((d) => d >= 16).length} ` +
      `(longest wait ${Math.round(Math.max(0, ...perf.keyDelays))} ms); calls: ${JSON.stringify(counts)}; typing ${typingMs} ms`,
  );
  // One save at the end, plus one for each MEMO_SAVE_MAX_WAIT_MS the typing lasted.
  expect(counts.update).toBeGreaterThanOrEqual(1);
  expect(counts.update).toBeLessThanOrEqual(1 + Math.floor(typingMs / MEMO_SAVE_MAX_WAIT_MS));
  expect(counts.get).toBe(0);
  // Each save patches the big note's row in place: no list is read again.
  expect(counts.lists).toBe(0);
  expect(counts.bytes).toBeLessThan(100_000 * counts.update);
  // The save went through: the note holds the text typed, and is still 1 MiB.
  const saved = await page.evaluate(
    ([id, typed]) => {
      const text = (window as unknown as { __stenoMock: Mock }).__stenoMock.memoBody(id);
      return { at: text.indexOf(typed), bytes: new TextEncoder().encode(text).length };
    },
    [bigId!, TYPED] as const,
  );
  if (middle) expect(saved.at).toBeGreaterThan(300_000);
  else expect(saved.at).toBeGreaterThanOrEqual(0);
  expect(saved.bytes).toBe(1_048_576);
  return { long: perf.long.filter((d) => d > 50), waiting: perf.keyDelays.filter((d) => d >= 16).length };
}

for (const big of SHAPES)
  for (const middle of [false, true]) {
    const shape = `${big.name}, typed ${middle ? 'in its middle' : 'at its start'}`;
    test(`5,000 notes and a 1 MiB note ${shape} stay responsive while typing, and each save costs one small call`, async ({ page }) => {
      test.setTimeout(120_000);
      expect(TYPED).toHaveLength(200);
      const first = await typeInBigNote(page, big, middle, shape);
      if (first.long.length === 0 && first.waiting <= MAX_WAITING_KEYS) return;
      // Over a time budget: the machine's pause or the editor's work? Once more, from a new load.
      await page.goto('about:blank');
      const again = await typeInBigNote(page, big, middle, `${shape}, again`);
      if (first.long.length > 0) expect(again.long, `long tasks, after ${JSON.stringify(first.long)} the first time`).toEqual([]);
      if (first.waiting > MAX_WAITING_KEYS)
        expect(again.waiting, `keys waiting, after ${first.waiting} the first time`).toBeLessThanOrEqual(MAX_WAITING_KEYS);
    });
  }
