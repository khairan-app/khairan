// The group « À cocher dans vos notes » of « Décisions & actions » (#1324).
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteBoxFilter, NoteBoxes, NoteBoxesPage } from '../types';
import { projects } from '../projects.svelte';
import { runToastAction, toasts } from '../ui.svelte';
import Actions from '../../routes/Actions.svelte';

const store = vi.hoisted(() => ({
  notes: [] as NoteBoxes[],
  pageSize: 20,
  leftOut: false,
  reads: [] as NoteBoxFilter[],
  ticks: [] as [number, { revision: number; line: number; text: string; done: boolean }][],
  listeners: [] as ((e: unknown) => void)[],
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  openExternal: () => {},
  api: new Proxy({}, {
    get: (_, k: string) => async (...args: unknown[]) => {
      if (k === 'listNoteBoxes') {
        const f = (args[0] ?? {}) as NoteBoxFilter;
        store.reads.push(f);
        const found = store.notes
          .map((n) => ({ ...n, boxes: n.boxes.filter((b) => !f.status || b.done === (f.status === 'done')).map((b) => ({ ...b })) }))
          .filter((n) => n.boxes.length);
        const from = f.after ? found.findIndex((n) => n.id === f.after!.id) + 1 : 0;
        const notes = found.slice(from, from + Math.min(f.limit ?? store.pageSize, store.pageSize));
        const last = notes.at(-1);
        const next = from + notes.length < found.length && last ? { updated_at: '', id: last.id } : null;
        return { notes, next, confidential_left_out: !f.after && store.leftOut } satisfies NoteBoxesPage;
      }
      if (k === 'getMemo') return { revision: store.notes.find((n) => n.id === args[0])!.revision };
      if (k === 'tickNoteBox') {
        const [id, box] = args as [number, { revision: number; line: number; text: string; done: boolean }];
        store.ticks.push([id, box]);
        const n = store.notes.find((x) => x.id === id)!;
        const b = n.boxes.find((x) => x.line === box.line && x.text === box.text);
        if (!b || n.revision !== box.revision) throw { message: 'Cette note a été modifiée ailleurs.', code: 'memo_conflict' };
        b.done = box.done;
        n.revision++;
        return { id, revision: n.revision };
      }
      return [];
    },
  }),
  onEvent: (name: string, run: (e: unknown) => void) => {
    if (name !== 'steno://memos') return () => {};
    store.listeners.push(run);
    return () => store.listeners.splice(store.listeners.indexOf(run), 1);
  },
  onResync: () => () => {},
}));

const note = (id: number, title: string, texts: string[], more = 0): NoteBoxes => ({
  id, title, first_line: '', created_at: '2026-11-30T09:00:00+01:00', revision: 1, more,
  boxes: texts.map((text, i) => ({ line: i + 1, text, find: text, done: false })),
});

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle(ms = 0) {
  await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function open() {
  component = mount(Actions, { target });
  await settle();
}

const group = () => target.querySelector<HTMLElement>('section.boxes');
const ticks = () => [...(group()?.querySelectorAll<HTMLInputElement>('input.tick') ?? [])];
const labels = () => ticks().map((b) => b.getAttribute('aria-label')!.replace('Fait : ', ''));
const box = (text: string) => ticks().find((b) => b.getAttribute('aria-label') === `Fait : ${text}`)!;
const messages = () => toasts.list.map((m) => m.text);
const choose = (label: string, value: string) => {
  const field = target.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`)!;
  field.value = value;
  field.dispatchEvent(new Event('change', { bubbles: true }));
};
function press(b: HTMLInputElement) {
  b.focus();
  b.click();
}
const changed = (write_id: number | null = null) => store.listeners.forEach((run) => run({ id: null, write_id }));

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  store.notes = [note(2, 'Courses', ['Piles', 'Café']), note(1, 'Semaine', ['Appeler le client'])];
  store.pageSize = 20;
  store.leftOut = false;
  store.reads = [];
  store.ticks = [];
  store.listeners = [];
  toasts.list.length = 0;
  projects.list = [];
  projects.loaded = true;
});
afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('the checkboxes of notes', () => {
  it('are gathered by note, each title and each line leading to the note', async () => {
    await open();
    expect(group()!.querySelector('h2')!.textContent).toBe('À cocher dans vos notes');
    expect([...group()!.querySelectorAll('h3 a')].map((a) => [a.textContent!.trim(), a.getAttribute('href')])).toEqual([
      ['Courses', '#/notes/2'],
      ['Semaine', '#/notes/1'],
    ]);
    expect(labels()).toEqual(['Piles', 'Café', 'Appeler le client']);
    const link = [...group()!.querySelectorAll('li a')].find((a) => a.textContent === 'Appeler le client')!;
    expect(link.getAttribute('href')).toBe('#/notes/1?find=Appeler%20le%20client');
    expect(target.querySelector('.empty')).toBeNull();
    expect(target.textContent).not.toContain('confidentielles');
  });

  it('are ticked on the revision read, with « Annuler », and the focus goes on to the next one', async () => {
    await open();
    press(box('Piles'));
    await settle(700);
    expect(store.ticks).toEqual([[2, expect.objectContaining({ revision: 1, line: 1, text: 'Piles', done: true })]]);
    expect(labels()).toEqual(['Café', 'Appeler le client']);
    expect(document.activeElement).toBe(box('Café'));
    expect(messages()).toEqual(['Case cochée. « Piles »']);

    runToastAction(toasts.list[0].id);
    await settle();
    expect(store.ticks[1]).toEqual([2, expect.objectContaining({ revision: 2, line: 1, done: false })]);
    expect(labels()).toEqual(['Piles', 'Café', 'Appeler le client']);
  });

  it('are ticked one after the other in the same note, and unticked, without leaving « Toutes »', async () => {
    await open();
    choose('Statut', 'all');
    await settle();
    press(box('Piles'));
    press(box('Café'));
    await settle(700);
    expect(store.ticks.map(([, b]) => b.revision)).toEqual([1, 2]);
    expect(ticks().map((b) => b.checked)).toEqual([true, true, false]);

    press(box('Café'));
    await settle();
    expect(store.ticks[2][1]).toMatchObject({ revision: 3, done: false });
    // As for an action reopened in view: its earlier message goes, and only the status region speaks.
    expect(messages()).toEqual(['Case cochée. « Piles »']);
    expect([...target.querySelectorAll('[role="status"]')].map((e) => e.textContent).join('')).toContain('Case décochée.');
  });

  it('change nothing when the box is gone, say so and are read again', async () => {
    await open();
    store.notes[0] = note(2, 'Courses', ['Sel']);
    store.notes[0].revision = 4;
    press(box('Piles'));
    await settle();
    expect(messages()).toEqual(['Cette note a changé : la case n’a pas été modifiée.']);
    expect(labels()).toEqual(['Sel', 'Appeler le client']);
    expect(ticks()[0].checked).toBe(false);
  });

  it('follow the status and the project, and are hidden when a person or a date is chosen', async () => {
    projects.list = [{ id: 7, name: 'Cygne', archived: false } as never];
    await open();
    expect(store.reads.at(-1)).toEqual({ status: 'open', limit: 20 });
    choose('Projet', '7');
    choose('Statut', 'done');
    await settle();
    expect(store.reads.at(-1)).toEqual({ status: 'done', projectId: 7, limit: 20 });
    expect(group()).toBeNull();
    choose('Statut', 'all');
    await settle();
    expect(store.reads.at(-1)).toEqual({ projectId: 7, limit: 20 });

    const from = target.querySelector<HTMLInputElement>('input[type="date"]')!;
    from.value = '2026-11-01';
    from.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    expect(group()).toBeNull();
  });

  it('say where both come from when there is neither an action nor a box', async () => {
    store.notes = [];
    await open();
    expect(group()).toBeNull();
    expect(target.querySelector('.empty')!.textContent).toContain('Aucune action en attente.');
    expect(target.querySelector('.empty')!.textContent).toContain('comptes rendus de vos réunions');
    expect(target.querySelector('.empty')!.textContent).toContain('cases à cocher de vos notes');
  });

  it('say that those of confidential notes are not here', async () => {
    store.leftOut = true;
    await open();
    expect(target.textContent).toContain('Les cases de vos notes confidentielles n’apparaissent pas ici.');
  });

  it('show the other boxes of a long note in the note, and the next notes on demand', async () => {
    store.notes = [note(3, 'Longue', ['Une'], 5), ...store.notes];
    store.pageSize = 1;
    await open();
    const rest = [...group()!.querySelectorAll('a')].find((a) => a.textContent === 'Voir les 5 autres dans la note')!;
    expect(rest.getAttribute('href')).toBe('#/notes/3');
    expect(labels()).toEqual(['Une']);
    const more = [...group()!.querySelectorAll('button')].find((b) => b.textContent === 'Afficher plus')!;
    more.click();
    await settle();
    expect(labels()).toEqual(['Une', 'Piles', 'Café']);
  });

  it('are read once for many changes of notes, and not at all once the page is closed', async () => {
    await open();
    const before = store.reads.length;
    for (let i = 0; i < 20; i++) changed();
    await settle(700);
    expect(store.reads.length).toBe(before + 1);
    changed();
    await unmount(component!);
    component = null;
    await settle(700);
    expect(store.reads.length).toBe(before + 1);
    expect(store.listeners).toEqual([]);
  });
});
