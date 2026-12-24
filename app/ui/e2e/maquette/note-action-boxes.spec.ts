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
