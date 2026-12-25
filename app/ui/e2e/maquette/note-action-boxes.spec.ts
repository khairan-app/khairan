// #1097: the box of a note's item that starts with an action is that action's status, both ways,
// and the `/` menu inserts such lists. Against the fake backend (mock.ts).
import { expect, test, type Page } from '@playwright/test';

type Mock = { createMemo(title: string, body: string): number; memoBody(id: number): string; invokeNow(cmd: string, args?: unknown): unknown; callCount(cmd: string): number; resetCounts(): void };
type Action = { id: number; meeting_id: string; text: string; status: string };

const FIRST = 'Ajouter la reprise sur erreur dans ms-booking';
const DONE = 'Mettre à jour APP-1251 avec les résultats Datadog';
const mock = <T>(page: Page, run: (m: Mock, arg: string) => T, arg = '') =>
  page.evaluate(([f, a]) => new Function('m', 'a', `return (${f})(m, a)`)((window as never as { __stenoMock: unknown }).__stenoMock, a), [run.toString(), arg]) as Promise<T>;
const actions = (page: Page) => mock(page, (m) => m.invokeNow('list_actions', { filter: {} }) as Action[]);
const statusOf = async (page: Page, text: string) => (await actions(page)).find((a) => a.text === text)!.status;
const bodyOf = (page: Page, id: number) => mock(page, (m, a) => m.memoBody(Number(a)), String(id));
const editor = (page: Page) => page.locator('main').getByRole('textbox', { name: 'Texte de la note' });
const boxes = (page: Page) => editor(page).locator('input.cm-task');

async function note(page: Page, ...texts: string[]): Promise<number> {
  const all = await actions(page);
  const lines = texts.map((text) => {
    const a = all.find((x) => x.text === text)!;
    return `- [ ] [${a.text}](steno:action/${a.meeting_id}/${a.id})`;
  });
  const id = await mock(page, (m, body) => m.createMemo('Ma semaine', body), [...lines, '- [ ] Relire mes notes', 'fin'].join('\n'));
  await page.goto(`/#/notes/${id}`);
  return id;
}

async function openApp(page: Page) {
  await page.goto('/#/notes');
  await expect(page.locator('main').getByRole('heading', { name: 'Notes', exact: true })).toBeVisible();
}

test('ticking in the note does the action, on the meeting page and in « Décisions & actions », and back', async ({ page }) => {
  await openApp(page);
  const id = await note(page, FIRST, DONE);
  // The status of the second one, done elsewhere, shows without the text changing.
  await expect(boxes(page).nth(1)).toBeChecked();
  await expect(boxes(page).nth(0)).not.toBeChecked();
  expect(await bodyOf(page, id)).toContain(`- [ ] [${DONE}]`);

  await boxes(page).nth(0).click();
  await expect(boxes(page).nth(0)).toBeChecked();
  await expect.poll(() => bodyOf(page, id)).toContain(`- [x] [${FIRST}]`);
  expect(await statusOf(page, FIRST)).toBe('done');
  const message = page.getByRole('status').filter({ hasText: 'Action marquée comme faite.' });
  await expect(message).toContainText(FIRST);

  await page.goto('/#/meetings/daily-cygne');
  const onMeeting = page.locator('main').getByRole('checkbox', { name: new RegExp(FIRST) });
  await expect(onMeeting).toBeChecked();
  await page.goto('/#/actions');
  const inList = page.locator('main').getByRole('checkbox', { name: `Fait : ${FIRST}`, exact: true });
  // The list shows open actions: a done one is not among them.
  await expect(page.locator('main input.tick').first()).toBeVisible();
  await expect(inList).toHaveCount(0);

  // Reopened on the meeting page: the note's box follows, its text does not.
  await page.goto('/#/meetings/daily-cygne');
  await onMeeting.click();
  await expect(onMeeting).not.toBeChecked();
  await page.goto(`/#/notes/${id}`);
  await expect(boxes(page).nth(0)).not.toBeChecked();
  expect(await bodyOf(page, id)).toContain(`- [x] [${FIRST}]`);

  // Done in « Décisions & actions »: the note's box follows.
  await page.goto('/#/actions');
  await inList.click();
  await expect(inList).toHaveCount(0);
  await page.goto(`/#/notes/${id}`);
  await expect(boxes(page).nth(0)).toBeChecked();
});

test('« Annuler » after a tick in the note gives the action and its box back', async ({ page }) => {
  await openApp(page);
  const id = await note(page, FIRST);
  await boxes(page).nth(0).click();
  await expect.poll(() => bodyOf(page, id)).toContain(`- [x] [${FIRST}]`);
  await page.getByRole('status').filter({ hasText: 'Action marquée comme faite.' }).getByRole('button', { name: 'Annuler' }).click();
  await expect(boxes(page).nth(0)).not.toBeChecked();
  await expect.poll(() => bodyOf(page, id)).toContain(`- [ ] [${FIRST}]`);
  expect(await statusOf(page, FIRST)).toBe('open');
});

test('the keyboard ticks an item with its action, and ⌘Z leaves the status alone', async ({ page }) => {
  await openApp(page);
  await note(page, FIRST);
  await editor(page).focus();
  await page.keyboard.press('ControlOrMeta+Home');
  await page.keyboard.press('End');
  await page.keyboard.press('ControlOrMeta+Enter');
  await expect(boxes(page).nth(0)).toBeChecked();
  expect(await statusOf(page, FIRST)).toBe('done');
  await page.keyboard.press('ControlOrMeta+z');
  await expect(boxes(page).nth(0)).toBeChecked();
  expect(await statusOf(page, FIRST)).toBe('done');
});

/** Enter on the menu's selected option: CodeMirror ignores it for 75 ms after the menu opens. */
async function accept(page: Page, name: string | RegExp) {
  await page.getByRole('option', { name }).first().waitFor();
  await page.waitForTimeout(100);
  await page.keyboard.press('Enter');
}

async function newNote(page: Page) {
  await openApp(page);
  const id = await mock(page, (m) => m.createMemo('Ma semaine', 'Semaine\n'));
  await page.goto(`/#/notes/${id}`);
  await editor(page).focus();
  await page.keyboard.press('ControlOrMeta+End');
  return id;
}

test('« Actions de la réunion… » inserts the actions of the meeting picked', async ({ page }) => {
  const id = await newNote(page);
  await page.keyboard.type('/actions');
  await accept(page, 'Actions de la réunion…');
  await expect(page.getByRole('status').filter({ hasText: 'Actions de quelle réunion ?' })).toBeVisible();
  await page.keyboard.type('Daily CYGNE');
  await accept(page, /Daily CYGNE/);
  await expect(boxes(page)).toHaveCount(3);
  await expect(boxes(page).nth(1)).toBeChecked();
  await expect.poll(() => bodyOf(page, id)).toContain(`- [x] [${DONE}](steno:action/daily-cygne/`);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(boxes(page)).toHaveCount(0);
});

test('« Mes actions ouvertes » inserts my open actions, overdue first', async ({ page }) => {
  const id = await newNote(page);
  await page.keyboard.type('/mes');
  await accept(page, 'Mes actions ouvertes');
  await expect(boxes(page).first()).toBeVisible();
  await expect.poll(() => bodyOf(page, id)).toContain(`Semaine\n- [ ] [${FIRST}](steno:action/daily-cygne/`);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(boxes(page)).toHaveCount(0);
});

test('typing in a note of 500 such boxes asks the core nothing per key', async ({ page }) => {
  await openApp(page);
  const all = await actions(page);
  const a = all.find((x) => x.text === FIRST)!;
  const body = `début\n\n${`- [ ] [${a.text}](steno:action/${a.meeting_id}/${a.id})\n`.repeat(500)}`;
  const id = await mock(page, (m, b) => m.createMemo('Grande liste', b), body);
  await page.goto(`/#/notes/${id}`);
  await expect(boxes(page).first()).toBeVisible();
  await editor(page).focus();
  await page.keyboard.press('ControlOrMeta+Home');
  await page.keyboard.press('End');
  await page.waitForTimeout(500);
  await mock(page, (m) => m.resetCounts());
  await page.keyboard.type(' de la semaine');
  await page.waitForTimeout(500);
  expect(await mock(page, (m) => m.callCount('resolve_links'))).toBe(0);
});

const LONG = 'Vérifier le quota de l’API des stations avec l’équipe plateforme avant la réunion de jeudi, puis prévenir Camille et Sacha si la limite est trop basse pour la mise en service';
const ADDRESS = 'https://exemple.fr/un/chemin/vraiment/tres/long/sans/aucune/espace/du/tout/jusqu-au-bout-de-la-ligne-et-encore-plus-loin-que-la-fin';

/** The note's widths, and where each item's box and chip are. */
const layout = (page: Page) =>
  editor(page).evaluate((content) => {
    // The column the note is shown in: a too wide note grows its own scroller with it.
    const pane = content.closest('main')!.getBoundingClientRect();
    return {
      overflow: Math.round(content.getBoundingClientRect().right - Math.min(pane.right, innerWidth)),
      items: [...content.querySelectorAll('.cm-line')].flatMap((line) => {
        const box = line.querySelector('.cm-task')?.getBoundingClientRect();
        const chip = line.querySelector('.cm-ref');
        if (!box || !chip) return [];
        const rects = [...chip.getClientRects()];
        return [
          {
            sameLine: Math.abs((rects[0].top + rects[0].bottom) / 2 - (box.top + box.bottom) / 2) < 8,
            lines: rects.length,
            out: Math.round(Math.max(...rects.map((r) => r.right)) - Math.min(pane.right, innerWidth)),
          },
        ];
      }),
    };
  });

for (const size of [
  { width: 1200, height: 780 },
  { width: 860, height: 560 },
])
  test(`long titles wrap inside the note, after their box, at ${size.width}×${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await openApp(page);
    const [a, b] = await actions(page);
    const item = (id: number, meeting: string, title: string) => `- [ ] [${title}](steno:action/${meeting}/${id})`;
    // Gone actions show the written label, with their status after it.
    const body = [
      item(9001, a.meeting_id, LONG),
      item(9002, a.meeting_id, ADDRESS),
      `- [ ] voir d’abord les notes puis [${LONG}](steno:action/${b.meeting_id}/9003)`,
      '- [ ] une case ordinaire avec un texte vraiment très long qui passe à la ligne comme on s’y attend dans une note',
      'fin',
    ].join('\n');
    const id = await mock(page, (m, text) => m.createMemo('Longs titres', text), body);
    await page.goto(`/#/notes/${id}`);
    await expect(editor(page).locator('.cm-ref-status').first()).toBeVisible();
    const seen = await layout(page);
    expect(seen.overflow).toBeLessThanOrEqual(0);
    expect(seen.items.map((i) => i.out <= 0)).toEqual([true, true, true]);
    expect(seen.items.slice(0, 2).map((i) => i.sameLine)).toEqual([true, true]);
    expect(seen.items[0].lines).toBeGreaterThan(1);
  });

test('arrows and a click on an item whose title takes several lines', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await openApp(page);
  const [a] = await actions(page);
  const chipLine = `- [ ] [${LONG}](steno:action/${a.meeting_id}/9001) après`;
  const id = await mock(page, (m, text) => m.createMemo('Flèches', text), `avant\n${chipLine}\nfin`);
  await page.goto(`/#/notes/${id}`);
  const chip = editor(page).locator('.cm-ref');
  // Its status arrives after the note and draws the item again: not while the caret crosses it.
  await expect(chip.locator('.cm-ref-status')).toBeVisible();
  /** The number of the line the caret is on, from 1. */
  const caretLine = () =>
    editor(page).evaluate((content) => {
      const node = getSelection()!.anchorNode!;
      return [...content.querySelectorAll('.cm-line')].findIndex((l) => l.contains(node)) + 1;
    });
  // Down from the first line, one press per visual line of the item, then out of it; up again.
  await editor(page).locator('.cm-line', { hasText: 'avant' }).first().click();
  const walk = async (key: string, to: number) => {
    const seen = [await caretLine()];
    for (let i = 0; i < 12 && seen.at(-1) !== to; i++) {
      await page.keyboard.press(key);
      seen.push(await caretLine());
    }
    return seen;
  };
  const down = await walk('ArrowDown', 3);
  expect(down.at(-1)).toBe(3);
  expect(down).toEqual([...down].sort());
  expect(down).toContain(2);
  const up = await walk('ArrowUp', 1);
  expect(up.at(-1)).toBe(1);
  expect(up).toEqual([...up].sort().reverse());
  expect(up).toContain(2);
  // A click at the right of the line's last letter, after the chip, puts the caret at the line's
  // end. How the title wraps depends on the fonts: the place is read, not assumed.
  const end = await chip.evaluate((e) => {
    const range = document.createRange();
    range.selectNodeContents(e.closest('.cm-line')!.lastChild!);
    e.closest('.cm-line')!.scrollIntoView({ block: 'end' });
    const last = [...range.getClientRects()].at(-1)!;
    return { x: last.right - 1, y: (last.top + last.bottom) / 2 };
  });
  await page.mouse.click(end.x, end.y);
  await page.keyboard.type('!');
  await expect.poll(() => bodyOf(page, id)).toContain(`/9001) après!\nfin`);
});
