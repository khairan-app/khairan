import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CompletionContext, acceptCompletion, currentCompletions, startCompletion, type CompletionResult } from '@codemirror/autocomplete';
import { StateEffect } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import { slashSource } from '../editor/slashMenu';
import type { Memo, MemoChangeKind, MemoSummary } from '../types';
import { navigate, router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { dialogs, toasts } from '../ui.svelte';
import { noteHost } from '../editor/noteHost';
import { ApiError, MEMO_CONFLICT } from '../errors';
import type { LinkRef, ResolvedLink } from '../types';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';
import Notes from '../../routes/Notes.svelte';

// The note editor (#1081): saved while typing, never reverted by a reload, never left empty.

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  createMemo: vi.fn(),
  updateMemo: vi.fn(),
  deleteMemo: vi.fn(),
  setMemoTags: vi.fn(),
  resolveLinks: vi.fn(),
  findLinkTargets: vi.fn(),
  exportMemo: vi.fn(),
  listMemos: vi.fn(),
  listTags: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
  writeIds: [] as (number | undefined)[],
  /** The `baseRevision` of each `updateMemo`, kept apart like `writeIds`. */
  baseRevisions: [] as (number | undefined)[],
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        // The editor's `writeId` and `baseRevision` are kept apart (`mocks.writeIds`,
        // `mocks.baseRevisions`): the tests look at what is written.
        k === 'updateMemo'
          ? (id: number, { writeId, baseRevision, ...patch }: { writeId?: number; baseRevision?: number }) => {
              mocks.writeIds.push(writeId);
              mocks.baseRevisions.push(baseRevision);
              return mocks.updateMemo(id, patch);
            }
          : k === 'createMemo'
            ? ({ writeId, ...input }: { writeId?: number }) => {
                mocks.writeIds.push(writeId);
                return mocks.createMemo(input);
              }
            : k in mocks && k !== 'handlers'
              ? mocks[k as 'getMemo']
              : async () => null,
    },
  ),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));

const memo = (extra: Partial<Memo> = {}): Memo => ({
  id: 1, title: 'Atelier du jeudi', body: 'Un atelier court.', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-10T11:00:00+01:00', updated_at: '2026-12-10T11:20:00+01:00', revision: 1, ...extra,
});

const resolved = (r: LinkRef, extra: Partial<ResolvedLink> = {}): ResolvedLink => ({
  kind: r.kind, target: r.target, status: 'found', title: 'Point budget Cygne', date: null, meeting_id: null,
  segment_id: null, person_key: null, confidential: false, ...extra,
});
const toastTexts = () => toasts.list.map((x) => x.text);

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;
let stored: Memo;

/** A character starts or ends being composed in the focused body (an accent, an input method). */
function compose(phase: 'start' | 'end') {
  bodyView().focus();
  bodyView().contentDOM.dispatchEvent(new CompositionEvent(`composition${phase}`, { bubbles: true }));
}

async function settle(ms = 0) {
  if (ms) await vi.advanceTimersByTimeAsync(ms);
  for (let i = 0; i < 6; i++) {
    await vi.advanceTimersByTimeAsync(0);
    flushSync();
  }
  await tick();
}
const titleField = () => target.querySelector<HTMLTextAreaElement>('textarea[data-memo-title]')!;
/** The body's editable element (CodeMirror's content DOM). */
const bodyField = () => target.querySelector<HTMLElement>('[data-memo-body]')!;
const bodyView = () => EditorView.findFromDOM(bodyField())!;
const bodyText = () => bodyView().state.doc.toString();
function typeIn(el: HTMLInputElement | HTMLTextAreaElement, text: string) {
  el.focus();
  el.value = text;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}
/** Types in the body: focused, then its whole text replaced as a user edit. */
function typeInBody(text: string) {
  const view = bodyView();
  view.focus();
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, userEvent: 'input.type' });
  flushSync();
}
function blurBody() {
  bodyField().blur();
  flushSync();
}
/** The window is closed: the app only hides it (the document's `visibilityState` turns `hidden`). */
function hideWindow() {
  Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true });
  document.dispatchEvent(new Event('visibilitychange'));
}
/** `steno://memos` as when several notes changed at once: every listener reads again. */
const emit = (name: string) => {
  for (const f of mocks.handlers.get(name) ?? []) f(name === 'steno://memos' ? { id: null, change: 'meta', memo: null } : null);
};
/** What `update_memo` answers and `steno://memos` carries: the note without its body. */
const summaryOf = ({ body, ...rest }: Memo): MemoSummary => ({ ...rest, first_line: body.split('\n')[0] ?? '', excerpt: '' });
/** `steno://memos` for one note, as the core emits it: its summary as stored now (`m`, else `stored`). */
const emitMemo = (id: number, change: MemoChangeKind, m: Memo | null = stored, writeId: number | null = null) => {
  const payload = { id, change, memo: change === 'deleted' || !m ? null : summaryOf(m), write_id: writeId };
  for (const f of mocks.handlers.get('steno://memos') ?? []) f(payload);
};
/** The next `update_memo` stores the note at `at` and emits its event before answering, as the core does. */
function nextSaveAt(at: string) {
  mocks.updateMemo.mockImplementationOnce(async (_id: number, patch: Partial<Memo>) => {
    stored = { ...stored, ...patch, updated_at: at };
    emitMemo(stored.id, patch.body !== undefined ? 'body' : 'meta', stored, mocks.writeIds.at(-1) ?? null);
    return summaryOf(stored);
  });
}
async function edit(id: number | null, oncreated?: (id: number) => void) {
  const c = mount(MemoEditor, { target, props: { id, oncreated } });
  components.push(c);
  await settle();
  return c;
}
async function leave(c: ReturnType<typeof mount>) {
  components = components.filter((x) => x !== c);
  await unmount(c);
  await settle();
}

beforeEach(() => {
  vi.useFakeTimers();
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  mocks.writeIds = [];
  mocks.baseRevisions = [];
  stored = memo();
  mocks.getMemo.mockReset().mockImplementation(async () => ({ ...stored, tags: [...stored.tags] }));
  mocks.createMemo.mockReset().mockImplementation(async (input: { title?: string; body?: string }) => {
    stored = memo({ id: 7, title: input.title ?? '', body: input.body ?? '' });
    return { ...stored };
  });
  mocks.updateMemo.mockReset().mockImplementation(async (_id: number, patch: Partial<Memo> & { projectId?: number | null }) => {
    const { projectId, ...rest } = patch;
    stored = { ...stored, ...rest, ...(projectId !== undefined ? { project_id: projectId } : {}) };
    return { ...stored };
  });
  mocks.deleteMemo.mockReset().mockResolvedValue(null);
  mocks.setMemoTags.mockReset().mockImplementation(async (_id: number, tags: string[]) => tags);
  mocks.exportMemo.mockReset().mockResolvedValue('# Atelier du jeudi\n');
  mocks.resolveLinks.mockReset().mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r)));
  mocks.findLinkTargets.mockReset().mockResolvedValue([]);
  toasts.list = [];
  mocks.listMemos.mockReset().mockResolvedValue([]);
  mocks.listTags.mockReset().mockResolvedValue([]);
  projects.list = [
    { id: 1, name: 'CYGNE', archived: false, confidential: false },
    { id: 2, name: 'Brindille', archived: false, confidential: true },
  ] as never;
  projects.loaded = true;
  dialogs.current = null;
});
afterEach(async () => {
  // Restores the document's own `visibilityState` (the window-close tests hide it).
  delete (document as unknown as Record<string, unknown>).visibilityState;
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
  vi.useRealTimers();
});

describe('Note editor', () => {
  it('a reload while typing does not revert the text', async () => {
    await edit(1);
    expect(bodyText()).toBe('Un atelier court.');
    typeInBody('Un atelier court pour présenter la page');
    // The core still has the older text (a reload caused by another write, or by an earlier save).
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier court pour présenter la page');
    // Nor does a reload bringing a text changed elsewhere, focused or not: the user's text wins.
    stored = { ...stored, body: 'Changé ailleurs' };
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier court pour présenter la page');
    // Left, with a save that fails: the text is still unsaved, and still not reverted.
    mocks.updateMemo.mockRejectedValueOnce('Base de données indisponible.');
    blurBody();
    await settle();
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier court pour présenter la page');
    typeInBody('Un atelier court pour présenter la page');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, expect.objectContaining({ body: 'Un atelier court pour présenter la page' }));
    // The reload that the save itself causes does not revert it either.
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier court pour présenter la page');
  });

  it('a reload refreshes a field the user is not editing', async () => {
    await edit(1);
    stored = { ...stored, title: 'Atelier du vendredi', project_id: 1 };
    emit('steno://memos');
    await settle();
    expect(titleField().value).toBe('Atelier du vendredi');
    expect(target.querySelector<HTMLSelectElement>('select[data-memo-project]')!.value).toBe('1');
    // The body too, when it is not focused.
    stored = { ...stored, body: 'Un atelier long.' };
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier long.');
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('shows a change made elsewhere in a focused body, its caret kept in the text (#1279)', async () => {
    await edit(1);
    const v = bodyView();
    v.focus();
    v.dispatch({ selection: { anchor: 'Un atelier'.length } });
    stored = { ...stored, body: 'Demain, un atelier court.' };
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Demain, un atelier court.');
    expect(v.state.selection.main.head).toBe('Demain, un atelier'.length);
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('does not replace the body while a character is composed; applies the reload on blur', async () => {
    await edit(1);
    compose('start');
    stored = { ...stored, body: 'Changé ailleurs' };
    emit('steno://memos');
    await settle();
    expect(bodyText()).toBe('Un atelier court.');
    blurBody();
    expect(bodyText()).toBe('Changé ailleurs');
    // The value shown is the stored one: nothing is written back.
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('saves the body at once when the window is hidden', async () => {
    await edit(1);
    typeInBody('Un atelier court, salle Nova, 10 h');
    hideWindow();
    // No debounce wait: only the queued promises run.
    await settle();
    expect(mocks.updateMemo).toHaveBeenCalledWith(1, { body: 'Un atelier court, salle Nova, 10 h' });
  });

  it('a / menu item applied to a note made only of « /ti » never writes it empty nor deletes it', async () => {
    stored = memo({ title: '', body: '' });
    const c = await edit(1);
    typeInBody('/ti');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, { body: '/ti' });
    const view = bodyView();
    // Every text the editor reports, to see the intermediate empty one.
    const reported: string[] = [];
    view.dispatch({ effects: StateEffect.appendConfig.of(EditorView.updateListener.of((u) => u.docChanged && reported.push(u.state.doc.toString()))) });
    view.dispatch({ selection: { anchor: 3 } });
    const menu = slashSource(new CompletionContext(view.state, 3, true)) as CompletionResult;
    const heading = menu.options[0];
    expect(heading.label).toBe('Titre 1');
    (heading.apply as (v: EditorView, c: unknown, from: number, to: number) => void)(view, heading, menu.from, 3);
    flushSync();
    expect(reported).toEqual(['', '# ']);
    await settle(1000);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(2);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, { body: '# ' });
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
    await leave(c);
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
    expect(mocks.updateMemo).toHaveBeenCalledTimes(2);
  });

  it('a reload leaves the focused field alone until it is left', async () => {
    await edit(1);
    titleField().focus();
    stored = { ...stored, title: 'Atelier du vendredi' };
    emit('steno://memos');
    await settle();
    expect(titleField().value).toBe('Atelier du jeudi');
    titleField().blur();
    flushSync();
    expect(titleField().value).toBe('Atelier du vendredi');
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('a note created from [[ after the page is left gets its reference saved into the note left', async () => {
    let answer: (m: Memo) => void = () => {};
    const c = await edit(1);
    typeInBody('Voir [[Nouvelle note');
    const view = bodyView();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    startCompletion(view);
    await settle(300);
    expect(currentCompletions(view.state).map((o) => o.label)).toEqual(['Créer la note « Nouvelle note »']);
    mocks.createMemo.mockImplementationOnce(() => new Promise<Memo>((r) => (answer = r)));
    expect(acceptCompletion(view)).toBe(true);
    await leave(c);
    // The text as typed is saved when the page is left; the reference once the note exists.
    expect(mocks.updateMemo).toHaveBeenCalledExactlyOnceWith(1, { body: 'Voir [[Nouvelle note' });
    answer(memo({ id: 8, title: 'Nouvelle note', body: '' }));
    await settle();
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, { body: 'Voir [Nouvelle note](steno:note/8)' });
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
  });

  it('a note created from [[ after the note left was emptied and deleted is deleted too', async () => {
    let answer: (m: Memo) => void = () => {};
    stored = memo({ title: '', body: '' });
    const c = await edit(1);
    typeInBody('[[Nouvelle note');
    const view = bodyView();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    startCompletion(view);
    await settle(300);
    mocks.createMemo.mockImplementationOnce(() => new Promise<Memo>((r) => (answer = r)));
    expect(acceptCompletion(view)).toBe(true);
    view.dispatch({ changes: { from: 0, to: view.state.doc.length }, userEvent: 'delete' });
    flushSync();
    await leave(c);
    expect(mocks.deleteMemo).toHaveBeenCalledExactlyOnceWith(1);
    answer(memo({ id: 8, title: 'Nouvelle note', body: '' }));
    await settle();
    expect(mocks.deleteMemo).toHaveBeenLastCalledWith(8);
    expect(mocks.updateMemo).not.toHaveBeenCalledWith(1, { body: '[Nouvelle note](steno:note/8)' });
  });

  it('leaving within 400 ms still saves', async () => {
    const c = await edit(1);
    typeIn(titleField(), 'Atelier du jeudi matin');
    await leave(c);
    expect(mocks.updateMemo).toHaveBeenCalledExactlyOnceWith(1, { title: 'Atelier du jeudi matin' });
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
  });

  it('a line break pasted in the title becomes a space: the title stays one line (#1254)', async () => {
    const c = await edit(1);
    typeIn(titleField(), 'Atelier\ndu vendredi');
    expect(titleField().value).toBe('Atelier du vendredi');
    await leave(c);
    expect(mocks.updateMemo).toHaveBeenCalledExactlyOnceWith(1, { title: 'Atelier du vendredi' });
  });

  it('leaving right after typing in the body still saves the body', async () => {
    const c = await edit(1);
    typeInBody('Un atelier court, salle Nova');
    await leave(c);
    expect(mocks.updateMemo).toHaveBeenCalledExactlyOnceWith(1, { body: 'Un atelier court, salle Nova' });
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
  });

  it('a body saved after leaving does not look for confidential references again', async () => {
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r, { confidential: true })));
    stored = memo({ confidential: true, body: 'Voir [Revue](steno:meeting/m1).' });
    const c = await edit(1);
    await settle(200);
    const asked = mocks.resolveLinks.mock.calls.length;
    typeInBody('Voir [Revue](steno:meeting/m1) et [Bilan](steno:meeting/m3).');
    await leave(c);
    expect(mocks.updateMemo).toHaveBeenCalledExactlyOnceWith(1, { body: 'Voir [Revue](steno:meeting/m1) et [Bilan](steno:meeting/m3).' });
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(asked);
  });

  it('closing the window within 400 ms saves the note', async () => {
    await edit(1);
    typeInBody('Un atelier court, salle Nova');
    hideWindow();
    await settle();
    expect(mocks.updateMemo).toHaveBeenCalledWith(1, { body: 'Un atelier court, salle Nova' });
  });

  it('closing the window right after typing a new note saves what follows its first character', async () => {
    await edit(null);
    typeInBody('I');
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledWith(expect.objectContaining({ body: 'I' }));
    typeInBody('Idée onboarding');
    hideWindow();
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledTimes(1);
    expect(mocks.updateMemo).toHaveBeenCalledWith(7, { body: 'Idée onboarding' });
  });

  it('a new note is created on the first character and not before', async () => {
    const c = await edit(null);
    await settle(1000);
    await leave(c);
    expect(mocks.createMemo).not.toHaveBeenCalled();
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('a new note is created once, and what is typed meanwhile is saved after', async () => {
    let resolve!: () => void;
    mocks.createMemo.mockImplementationOnce(
      (input: { title?: string; body?: string }) =>
        new Promise<Memo>((r) => (resolve = () => r((stored = memo({ id: 7, title: input.title ?? '', body: input.body ?? '' }))))),
    );
    const created = vi.fn();
    await edit(null, created);
    typeInBody('C');
    await settle(400);
    typeInBody('Courses');
    await settle(400);
    typeInBody('Courses vendredi');
    await settle(400);
    expect(mocks.createMemo).toHaveBeenCalledTimes(1);
    expect(mocks.createMemo).toHaveBeenCalledWith(expect.objectContaining({ body: 'C' }));
    resolve();
    await settle();
    expect(created).toHaveBeenCalledWith(7);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(7, expect.objectContaining({ body: 'Courses vendredi' }));
    expect(mocks.createMemo).toHaveBeenCalledTimes(1);
  });

  it('an emptied note is never saved empty and is deleted when left', async () => {
    const c = await edit(1);
    typeIn(titleField(), '');
    typeInBody('  \n');
    await settle(1000);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
    // A reload meanwhile does not bring the old text back.
    emit('steno://memos');
    await settle();
    expect(titleField().value).toBe('');
    await leave(c);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
    expect(mocks.deleteMemo).toHaveBeenCalledWith(1);
  });

  it('a note only looked at is not deleted, even without text', async () => {
    stored = memo({ title: '', body: '' });
    const c = await edit(1);
    await leave(c);
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
  });

  it('a confidential project locks the toggle', async () => {
    stored = memo({ project_id: 2, confidential: true });
    await edit(1);
    const toggle = target.querySelector<HTMLInputElement>('input[data-memo-confidential]')!;
    expect(toggle.checked).toBe(true);
    expect(toggle.disabled).toBe(true);
    expect(target.textContent).toContain('Le projet de cette note est confidentiel.');
    // Shown, not only on hover or to a screen reader.
    const reason = target.querySelector('#memo-conf-reason')!;
    expect(reason.classList.contains('sr-only')).toBe(false);
    expect(toggle.getAttribute('aria-describedby')).toBe('memo-conf-reason');
  });

  it('delete asks first', async () => {
    location.hash = '#/notes/1';
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    await edit(1);
    target.querySelector<HTMLButtonElement>('button[aria-label="Actions sur la note"]')!.click();
    await settle();
    const del = [...target.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((b) => b.textContent?.includes('Supprimer'))!;
    del.click();
    await settle();
    expect(dialogs.current?.title).toBe('Supprimer cette note ?');
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
    dialogs.current!.resolve(true);
    await settle();
    expect(mocks.deleteMemo).toHaveBeenCalledWith(1);
    expect(router.route.path).toBe('/notes');
  });

  it('« Annuler » is offered only for a note that went to the trash (#1169)', async () => {
    for (const trashed of [true, false]) {
      toasts.list = [];
      mocks.deleteMemo.mockResolvedValueOnce({ trashed });
      router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
      await edit(1);
      target.querySelector<HTMLButtonElement>('button[aria-label="Actions sur la note"]')!.click();
      await settle();
      [...target.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((b) => b.textContent?.includes('Supprimer'))!.click();
      await settle();
      dialogs.current!.resolve(true);
      await settle();
      const shown = toasts.list.map((x) => [x.text, x.action?.label]);
      expect(shown).toEqual([trashed ? ['Note déplacée dans la corbeille.', 'Annuler'] : ['Note vide supprimée.', undefined]]);
      for (const c of components) await unmount(c);
      components = [];
    }
  });
});

describe('Note editor, title and project', () => {
  it('Enter in the title goes on to the body, the caret at its start; not while composing', async () => {
    stored = memo({ body: 'Pain\nLait' });
    await edit(1);
    titleField().focus();
    titleField().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true }));
    flushSync();
    expect(document.activeElement).toBe(titleField());
    // WebKit's order: the composition ends, then its Enter comes, `isComposing` false.
    titleField().dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '日本' }));
    titleField().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    flushSync();
    expect(document.activeElement).toBe(titleField());
    await vi.advanceTimersByTimeAsync(0);
    const enter = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    titleField().dispatchEvent(enter);
    flushSync();
    expect(enter.defaultPrevented).toBe(true);
    expect(bodyView().hasFocus).toBe(true);
    expect(bodyView().state.selection.main.head).toBe(0);
    expect(titleField().value).toBe('Atelier du jeudi');
  });

  it('a new note asked for a project opened before the projects are loaded is filed there once they are', async () => {
    projects.list = [];
    projects.loaded = false;
    const c = mount(MemoEditor, { target, props: { id: null, project: 1 } });
    components.push(c);
    await settle();
    expect(target.querySelector<HTMLSelectElement>('select[data-memo-project]')!.value).toBe('');
    projects.list = [{ id: 1, name: 'CYGNE', archived: false, confidential: false }] as never;
    projects.loaded = true;
    await settle();
    expect(target.querySelector<HTMLSelectElement>('select[data-memo-project]')!.value).toBe('1');
    typeInBody('Idée');
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledWith(expect.objectContaining({ body: 'Idée', projectId: 1 }));
  });
});

describe('Note editor events', () => {
  it('a note not found and a note that could not be read say different things; the second can be tried again', async () => {
    mocks.getMemo.mockResolvedValueOnce(null);
    const c = await edit(1);
    expect(target.querySelector('h2')?.textContent).toBe('Note introuvable');
    await leave(c);
    mocks.getMemo.mockRejectedValueOnce('base de données verrouillée');
    await edit(1);
    expect(target.querySelector('h2')?.textContent).toBe('La note n’a pas pu être ouverte');
    expect(target.textContent).toContain('base de données verrouillée');
    [...target.querySelectorAll('button')].find((b) => b.textContent === 'Réessayer')!.click();
    await settle();
    expect(titleField().value).toBe('Atelier du jeudi');
  });

  it('a note deleted elsewhere stops saving at once and can be created again with its text', async () => {
    stored = memo({ project_id: 1 });
    await edit(1);
    typeInBody('Un atelier court');
    emitMemo(1, 'deleted', null);
    await settle();
    expect(target.querySelector('h2')?.textContent).toBe('Cette note a été supprimée ailleurs');
    await settle(2_000);
    // The text typed was not written to the deleted note.
    expect(mocks.updateMemo).not.toHaveBeenCalled();
    [...target.querySelectorAll('button')].find((b) => b.textContent === 'La recréer avec ce texte')!.click();
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledExactlyOnceWith({ title: 'Atelier du jeudi', body: 'Un atelier court', projectId: 1, confidential: false });
    expect(router.route.path).toBe('/notes/7');
  });

  it('a note found gone when read again shows as deleted; a failed read again is reported', async () => {
    await edit(1);
    mocks.getMemo.mockRejectedValueOnce('lecture impossible');
    emit('steno://memos');
    await settle();
    expect(toastTexts()).toContain('lecture impossible');
    mocks.getMemo.mockResolvedValueOnce(null);
    emit('steno://memos');
    await settle();
    expect(target.querySelector('h2')?.textContent).toBe('Cette note a été supprimée ailleurs');
  });

  it('its own deletion is not taken for a deletion elsewhere', async () => {
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    await edit(1);
    // The core emits the deletion before answering.
    mocks.deleteMemo.mockImplementationOnce(async () => {
      emitMemo(1, 'deleted', null);
      return null;
    });
    target.querySelector<HTMLButtonElement>('button[aria-label="Actions sur la note"]')!.click();
    await settle();
    [...target.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((b) => b.textContent?.includes('Supprimer'))!.click();
    await settle();
    dialogs.current!.resolve(true);
    await settle();
    expect(mocks.deleteMemo).toHaveBeenCalledWith(1);
    expect(target.textContent).not.toContain('supprimée ailleurs');
  });

  it('its own body save does not read the note again', async () => {
    await edit(1);
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    nextSaveAt('U');
    typeInBody('Un atelier court, salle Nova');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    expect(bodyText()).toBe('Un atelier court, salle Nova');
  });

  it('the event of the note it creates is its own write: the note is not read back (#1155)', async () => {
    await edit(null);
    // The core emits the new note's event before it answers.
    mocks.createMemo.mockImplementationOnce(async (input: { title?: string; body?: string }) => {
      stored = memo({ id: 7, title: input.title ?? '', body: input.body ?? '' });
      emitMemo(7, 'body', stored, mocks.writeIds.at(-1) ?? null);
      return { ...stored };
    });
    typeInBody('Un atelier');
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledTimes(1);
    expect(mocks.writeIds).toEqual([expect.any(Number)]);
    expect(mocks.getMemo).not.toHaveBeenCalled();
    expect(bodyText()).toBe('Un atelier');
  });

  it('a body saved elsewhere in the same second as its own save is read, not taken for its own (#1125)', async () => {
    await edit(1);
    nextSaveAt('U');
    typeInBody('Un atelier court, salle Nova');
    await settle(400);
    expect(mocks.writeIds).toHaveLength(1);
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    // Another window saves the same note within that second: same `updated_at`, another writer.
    blurBody();
    stored = { ...stored, body: 'Un atelier long, salle Hublot', updated_at: 'U' };
    emitMemo(1, 'body', stored, 12345);
    await settle();
    expect(mocks.getMemo).toHaveBeenCalledTimes(2);
    expect(bodyText()).toBe('Un atelier long, salle Hublot');
    // And without any `write_id` (an older client): read too.
    stored = { ...stored, body: 'Un atelier, salle Hublot', updated_at: 'U' };
    emitMemo(1, 'body', stored);
    await settle();
    expect(mocks.getMemo).toHaveBeenCalledTimes(3);
    expect(bodyText()).toBe('Un atelier, salle Hublot');
  });

  it('text typed while its own save is in flight is kept', async () => {
    await edit(1);
    let answer!: () => void;
    mocks.updateMemo.mockImplementationOnce(
      (_id: number, patch: Partial<Memo>) =>
        new Promise<MemoSummary>((r) => (answer = () => r(summaryOf((stored = { ...stored, ...patch, updated_at: 'U' }))))),
    );
    typeInBody('Un atelier court');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    // Typed while the save is pending; its event comes before its answer.
    typeInBody('Un atelier court suite');
    emitMemo(1, 'body', { ...stored, body: 'Un atelier court', updated_at: 'U' }, mocks.writeIds[0]);
    answer();
    await settle();
    expect(bodyText()).toBe('Un atelier court suite');
    await settle(400);
    expect(bodyText()).toBe('Un atelier court suite');
    expect(mocks.updateMemo).toHaveBeenCalledTimes(2);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, { body: 'Un atelier court suite' });
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
  });

  it('a body from elsewhere waiting for blur does not revert what the user saved since', async () => {
    await edit(1);
    compose('start');
    stored = { ...stored, body: 'Changé ailleurs', updated_at: 'V' };
    emitMemo(1, 'body');
    await settle();
    expect(bodyText()).toBe('Un atelier court.');
    nextSaveAt('U');
    typeInBody('Un atelier court. xyz');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenCalledWith(1, { body: 'Un atelier court. xyz' });
    // Leaving the body: the user's saved text stays, and is not written over.
    blurBody();
    expect(bodyText()).toBe('Un atelier court. xyz');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
  });

  it('a body change from elsewhere is read and merged when the body is not focused', async () => {
    await edit(1);
    stored = { ...stored, body: 'Changé ailleurs', updated_at: 'V' };
    emitMemo(1, 'body');
    await settle();
    expect(mocks.getMemo).toHaveBeenCalledTimes(2);
    expect(bodyText()).toBe('Changé ailleurs');
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('a meta event for the open note updates its lock and title without a call', async () => {
    await edit(1);
    const toggle = target.querySelector<HTMLInputElement>('input[data-memo-confidential]')!;
    expect(toggle.checked).toBe(false);
    stored = { ...stored, confidential: true, title: 'Nouveau titre', updated_at: 'W', revision: 2 };
    emitMemo(1, 'meta');
    await settle();
    expect(toggle.checked).toBe(true);
    expect(titleField().value).toBe('Nouveau titre');
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    await settle(400);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('an event for another note changes nothing', async () => {
    await edit(1);
    emitMemo(2, 'body', memo({ id: 2, title: 'Courses vendredi', body: 'Pain', updated_at: 'X' }));
    emitMemo(2, 'meta', memo({ id: 2, title: 'Courses samedi', body: 'Pain', confidential: true, updated_at: 'Y' }));
    emitMemo(2, 'deleted', null);
    await settle(400);
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    expect(titleField().value).toBe('Atelier du jeudi');
    expect(bodyText()).toBe('Un atelier court.');
    expect(target.querySelector<HTMLInputElement>('input[data-memo-confidential]')!.checked).toBe(false);
    expect(mocks.updateMemo).not.toHaveBeenCalled();
  });

  it('the confidential reason is resolved on load, once per body save, and not again when references did not change', async () => {
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r, { confidential: r.target === 'm1' })));
    stored = memo({ confidential: true, body: 'Voir [Revue secrète](steno:meeting/m1).' });
    await edit(1);
    const reason = () => target.querySelector('#memo-conf-cites')?.textContent;
    // The reason, on load (the chips ask 150 ms later).
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(1);
    expect(reason()).toBe('Confidentielle : cite « Revue secrète »');
    await settle(200);
    // The chips.
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(2);
    // Two body saves that leave the reference alone, each with its own event.
    nextSaveAt('U1');
    typeInBody('Voir [Revue secrète](steno:meeting/m1). Suite');
    await settle(400);
    nextSaveAt('U2');
    typeInBody('Voir [Revue secrète](steno:meeting/m1). Suite et fin');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(2);
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(2);
    expect(reason()).toBe('Confidentielle : cite « Revue secrète »');
    // A new label for the same reference: the reason follows it, from what was resolved.
    nextSaveAt('U3');
    typeInBody('Voir [La revue](steno:meeting/m1). Suite et fin');
    await settle(400);
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(2);
    expect(reason()).toBe('Confidentielle : cite « La revue »');
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
  });

  it('the confidential reason is read again after a change made elsewhere', async () => {
    let secret = new Set(['m1']);
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r, { confidential: secret.has(r.target) })));
    stored = memo({ confidential: true, body: 'Voir [Revue](steno:meeting/m1) et [Atelier](steno:meeting/m2).' });
    await edit(1);
    const reason = () => target.querySelector('#memo-conf-cites')?.textContent;
    expect(reason()).toBe('Confidentielle : cite « Revue »');
    await settle(200);
    const asked = mocks.resolveLinks.mock.calls.length;
    // Another window cites a third meeting: the new reference is asked about.
    secret = new Set(['m1', 'm3']);
    stored = { ...stored, body: `${stored.body} Puis [Bilan](steno:meeting/m3).`, updated_at: 'V' };
    emitMemo(1, 'body');
    await settle();
    expect(reason()).toBe('Confidentielle : cite « Revue », « Bilan »');
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(asked + 1);
    // A meeting made confidential (several notes changed at once): everything is asked again.
    secret = new Set(['m1', 'm2', 'm3']);
    emit('steno://memos');
    await settle();
    expect(reason()).toBe('Confidentielle : cite « Revue », « Atelier », « Bilan »');
  });

  it('the confidential reason follows a cited meeting that stops being confidential, once per burst of events', async () => {
    let secret = new Set(['m1', 'm2']);
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r, { confidential: secret.has(r.target) })));
    stored = memo({ confidential: true, body: 'Voir [Revue](steno:meeting/m1) et [Atelier](steno:meeting/m2).' });
    await edit(1);
    const reason = () => target.querySelector('#memo-conf-cites')?.textContent;
    expect(reason()).toBe('Confidentielle : cite « Revue », « Atelier »');
    await settle(200);
    const asked = mocks.resolveLinks.mock.calls.length;
    // « Atelier » is no longer confidential: only `steno://meetings` says something changed.
    secret = new Set(['m1']);
    for (let i = 0; i < 5; i++) emit('steno://meetings');
    await settle(300);
    expect(reason()).toBe('Confidentielle : cite « Revue »');
    // Once for the reason, once for the chips (which follow `steno://meetings` already).
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(asked + 2);
    // None is any more: the note stays confidential (the flag is sticky), without a reason.
    secret = new Set();
    emit('steno://meetings');
    await settle(300);
    expect(reason()).toBeUndefined();
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
  });

  it('a public note does not ask about its references on steno://meetings', async () => {
    stored = memo({ body: 'Voir [Revue](steno:meeting/m1).' });
    await edit(1);
    await settle(200);
    const asked = mocks.resolveLinks.mock.calls.length;
    emit('steno://meetings');
    await settle(300);
    // The chips only.
    expect(mocks.resolveLinks).toHaveBeenCalledTimes(asked + 1);
  });
});

describe('Note routes', () => {
  it('switching to another note at once saves the one left, then opens the other', async () => {
    const others: Record<number, Memo> = { 2: memo({ id: 2, title: 'Courses vendredi', body: 'Pain' }) };
    mocks.getMemo.mockImplementation(async (id: number) => ({ ...(others[id] ?? stored) }));
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    components.push(mount(Notes, { target }));
    await settle();
    typeInBody('Un atelier court, jeudi 10 h');
    router.route = { path: '/notes/2', parts: ['notes', '2'], query: {} };
    await settle();
    expect(mocks.updateMemo).toHaveBeenCalledWith(1, { body: 'Un atelier court, jeudi 10 h' });
    expect(titleField().value).toBe('Courses vendredi');
    expect(bodyText()).toBe('Pain');
  });

  it('keeps the field, its focus and its text when /notes/new becomes /notes/<id>', async () => {
    router.route = { path: '/notes/new', parts: ['notes', 'new'], query: {} };
    components.push(mount(Notes, { target }));
    await settle();
    const field = bodyField();
    typeInBody('Idée');
    await settle(400);
    typeInBody('Idée onboarding');
    await settle();
    expect(router.route.path).toBe('/notes/7');
    expect(bodyField()).toBe(field);
    expect(document.activeElement).toBe(field);
    expect(bodyText()).toBe('Idée onboarding');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(7, expect.objectContaining({ body: 'Idée onboarding' }));
  });

  it('« Nouvelle note » while the new note is being created opens a fresh one; the first is still created', async () => {
    router.route = { path: '/notes/new', parts: ['notes', 'new'], query: {} };
    components.push(mount(Notes, { target }));
    await settle();
    let answer: (m: Memo) => void = () => {};
    mocks.createMemo.mockImplementationOnce(() => new Promise<Memo>((r) => (answer = r)));
    typeInBody('Idée');
    await settle();
    expect(mocks.createMemo).toHaveBeenCalledTimes(1);
    const link = [...target.querySelectorAll<HTMLAnchorElement>('a[href="#/notes/new"]')].find((a) => a.textContent?.includes('Nouvelle note'))!;
    const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });
    link.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(true);
    await settle();
    expect([titleField().value, bodyText()]).toEqual(['', '']);
    // The first note is created as its editor goes; the page stays on the fresh one.
    answer(memo({ id: 9, title: '', body: 'Idée' }));
    await settle();
    expect(router.route.path).toBe('/notes/new');
    expect([titleField().value, bodyText()]).toEqual(['', '']);
  });

  it('says why a note is confidential', async () => {
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) =>
      links.map((r) => resolved(r, { title: 'Point budget Cygne', confidential: r.target === 'm9' })));
    stored = memo({ confidential: true, body: 'Voir [Revue secrète](steno:meeting/m9) et [Atelier](steno:meeting/m2).' });
    await edit(1);
    await settle(400);
    const reason = target.querySelector('#memo-conf-cites');
    expect(reason?.textContent).toBe('Confidentielle : cite « Revue secrète »');
    expect(target.querySelector('input[data-memo-confidential]')!.getAttribute('aria-describedby')).toBe('memo-conf-cites');
  });

  it('shows the refusal when made public with a confidential reference left', async () => {
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r, { confidential: true })));
    stored = memo({ confidential: true, body: 'Voir [Revue secrète](steno:meeting/m9).' });
    await edit(1);
    const refusal = 'cette note cite du contenu confidentiel : « Revue secrète »';
    mocks.updateMemo.mockRejectedValueOnce(refusal);
    const toggle = target.querySelector<HTMLInputElement>('input[data-memo-confidential]')!;
    toggle.checked = false;
    toggle.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(toastTexts()).toContain(refusal);
    expect(toggle.checked).toBe(true);
  });

  it('picking a confidential target in a public note warns', () => {
    let isConfidential = false;
    const host = noteHost({ projectId: () => null, selfId: () => 1, confidential: () => isConfidential, navigate: () => {}, amend: async () => true });
    const picked = { kind: 'meeting', target: 'm9', title: 'Revue secrète', date: null, confidential: true } as never;
    host.picked(picked);
    expect(toastTexts()).toEqual(['Cette note deviendra confidentielle : elle cite un contenu confidentiel.']);
    toasts.list = [];
    isConfidential = true;
    host.picked(picked);
    expect(toastTexts()).toEqual([]);
  });

  it('creates a note on the fly in the same project and stays', async () => {
    stored = memo({ project_id: 1 });
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    mocks.createMemo.mockResolvedValueOnce(memo({ id: 8, title: 'Nouvelle note', project_id: 1 }));
    await edit(1);
    // The editor's host, built from the same state as the page's.
    const host = noteHost({ projectId: () => 1, selfId: () => 1, confidential: () => false, navigate: (r) => (router.route.path = r), amend: async () => true });
    expect(await host.createNote('Nouvelle note')).toBe(8);
    expect(mocks.createMemo).toHaveBeenCalledWith({ title: 'Nouvelle note', projectId: 1 });
    expect(router.route.path).toBe('/notes/1');
    // A failure is shown and gives no note.
    mocks.createMemo.mockRejectedValueOnce('Base de données indisponible.');
    expect(await host.createNote('Autre')).toBeNull();
    expect(toastTexts()).toContain('Base de données indisponible.');
    // The note being edited is not offered to itself.
    mocks.findLinkTargets.mockResolvedValueOnce([
      { kind: 'note', target: '1', title: 'Atelier du jeudi' },
      { kind: 'note', target: '2', title: 'Courses vendredi' },
    ]);
    expect((await host.find('a', ['note'])).map((x) => x.target)).toEqual(['2']);
    // One more than the menu shows: without the note itself, a full list still reads as cut.
    expect(mocks.findLinkTargets).toHaveBeenCalledWith({ query: 'a', kinds: ['note'], projectId: 1, limit: 21, memoId: 1 });
    const many = Array.from({ length: 21 }, (_, i) => ({ kind: 'note', target: String(i + 2), title: `Atelier ${i}` }));
    mocks.findLinkTargets.mockResolvedValueOnce(many);
    expect(await host.find('a', ['note'])).toHaveLength(20);
    mocks.findLinkTargets.mockResolvedValueOnce([{ kind: 'note', target: '1', title: 'Atelier du jeudi' }, ...many.slice(0, 20)]);
    expect(await host.find('a', ['note'])).toHaveLength(20);
  });

  it('updates stale titles in one undoable change, people aside', async () => {
    stored = memo({ body: '[Ancien](steno:meeting/m1) [Inès](steno:person/ines)' });
    mocks.resolveLinks.mockImplementation(async (links: LinkRef[]) => links.map((r) => resolved(r)));
    await edit(1);
    target.querySelector<HTMLButtonElement>('button[aria-label="Actions sur la note"]')!.click();
    await settle();
    const item = [...target.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((b) => b.textContent?.includes('Mettre à jour les titres'))!;
    item.click();
    await settle();
    expect(bodyText()).toBe('[Point budget Cygne](steno:meeting/m1) [Inès](steno:person/ines)');
    expect(toastTexts()).toContain('Titres mis à jour : 1');
    await settle(400);
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, expect.objectContaining({ body: bodyText() }));
    undo(bodyView());
    expect(bodyText()).toBe('[Ancien](steno:meeting/m1) [Inès](steno:person/ines)');
  });
});

describe('Note editor, a save that fails (#1149)', () => {
  const banner = () => target.querySelector<HTMLElement>('[data-memo-unsaved]');

  it('says the note is not saved, keeps the text, and asks before it is left', async () => {
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    location.hash = '#/notes/1';
    mocks.updateMemo.mockRejectedValue(new Error('Disque plein.'));
    await edit(1);
    typeInBody('Un atelier plus long.');
    await settle(400);
    expect(banner()?.textContent).toContain('Pas enregistrée · Disque plein.');
    expect(toastTexts()).toEqual(['Disque plein.']);
    expect(bodyText()).toBe('Un atelier plus long.');

    // Leaving: one more try, then the user decides; staying keeps everything.
    const tries = mocks.updateMemo.mock.calls.length;
    navigate('/notes');
    await settle();
    expect(mocks.updateMemo.mock.calls.length).toBe(tries + 1);
    expect(dialogs.current?.title).toBe('Quitter sans enregistrer ?');
    dialogs.current!.resolve(false);
    await settle();
    expect(router.route.path).toBe('/notes/1');
    expect(bodyText()).toBe('Un atelier plus long.');

    // « Réessayer » once the disk has room: saved, the banner goes, and leaving asks nothing.
    mocks.updateMemo.mockReset().mockImplementation(async (_id: number, patch: Partial<Memo>) => ({ ...(stored = { ...stored, ...patch }) }));
    [...banner()!.querySelectorAll('button')].find((b) => b.textContent === 'Réessayer')!.click();
    await settle();
    expect(mocks.updateMemo).toHaveBeenCalledWith(1, { body: 'Un atelier plus long.' });
    expect(banner()).toBeNull();
    dialogs.current = null;
    navigate('/notes');
    await settle();
    expect(dialogs.current).toBeNull();
    expect(router.route.path).toBe('/notes');
  });

  it('leaving without saving goes on once the user says so', async () => {
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    location.hash = '#/notes/1';
    mocks.updateMemo.mockRejectedValue(new Error('Disque plein.'));
    await edit(1);
    typeIn(titleField(), 'Atelier du vendredi');
    await settle(400);
    navigate('/notes');
    await settle();
    dialogs.current!.resolve(true);
    await settle();
    expect(router.route.path).toBe('/notes');
  });

  it('a note nearing 1 MB says how full it is', async () => {
    await edit(1);
    typeInBody('é'.repeat(480_000));
    await settle(5_000);
    expect(target.querySelector('[data-memo-full]')?.textContent).toContain('Note presque pleine : 91 %');
    expect(banner()).toBeNull();
    typeInBody('é'.repeat(600_000));
    await settle(5_000);
    expect(banner()?.textContent).toContain('Note trop longue pour être enregistrée');
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
  });
});

describe('Note editor, a note changed elsewhere (#1152)', () => {
  const conflictBanner = () => target.querySelector<HTMLElement>('[data-memo-conflict]');
  const button = (label: string) => [...(conflictBanner()?.querySelectorAll('button') ?? [])].find((b) => b.textContent === label);
  /** The core's rule: a write on an older revision than the stored one is refused; each write raises it. */
  function enforceRevisions() {
    mocks.updateMemo.mockReset().mockImplementation(async (_id: number, patch: Partial<Memo>) => {
      const base = mocks.baseRevisions.at(-1);
      if (base !== undefined && base !== stored.revision) throw new ApiError('Cette note a été modifiée ailleurs.', MEMO_CONFLICT);
      stored = { ...stored, ...patch, revision: stored.revision + 1 };
      return summaryOf(stored);
    });
  }
  /** Another window saves `body` while a character is composed in this one's: the change waits. */
  async function changedElsewhereWhileComposing(body: string) {
    compose('start');
    stored = { ...stored, body, revision: stored.revision + 1, updated_at: 'V' };
    emitMemo(1, 'body');
    await settle();
    compose('end');
  }

  beforeEach(() => {
    router.route = { path: '/notes/1', parts: ['notes', '1'], query: {} };
    location.hash = '#/notes/1';
    enforceRevisions();
  });

  it('each save carries the revision it was made on', async () => {
    await edit(1);
    typeInBody('Un atelier court, salle Nova');
    await settle(400);
    typeInBody('Un atelier court, salle Nova, 10 h');
    await settle(400);
    expect(mocks.baseRevisions).toEqual([1, 2]);
    expect(stored.body).toBe('Un atelier court, salle Nova, 10 h');
  });

  it('a save refused for a change made elsewhere: the text stays, the banner says so, nothing is tried again', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    typeInBody('Un atelier court, écrit ici');
    await settle(400);
    expect(conflictBanner()?.textContent).toContain('Modifiée ailleurs · ce que vous avez écrit n’est pas enregistré');
    expect(target.querySelector('[data-memo-unsaved]')).toBeNull();
    expect(bodyText()).toBe('Un atelier court, écrit ici');
    expect(stored.body).toBe('Changé ailleurs');
    typeInBody('Un atelier court, écrit ici, encore');
    await settle(60_000);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    expect(toastTexts()).toEqual([]);
  });

  // A box of the note ticked in « Décisions & actions » (#1324) is one more write elsewhere.
  it('a box ticked elsewhere while something typed is not saved: the text stays, the tick is not written over', async () => {
    stored = { ...stored, body: '- [ ] Acheter des piles' };
    await edit(1);
    typeInBody('- [ ] Acheter des piles\ntapé ici');
    stored = { ...stored, body: '- [x] Acheter des piles', revision: stored.revision + 1, updated_at: 'V' };
    emitMemo(1, 'body');
    await settle(400);
    expect(bodyText()).toBe('- [ ] Acheter des piles\ntapé ici');
    expect(stored.body).toBe('- [x] Acheter des piles');
    expect(conflictBanner()?.textContent).toContain('ce que vous avez écrit n’est pas enregistré');
  });

  it('« Garder ma version » writes what is shown here over the other version', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    typeInBody('Écrit ici');
    await settle(400);
    button('Garder ma version')!.click();
    await settle();
    expect(mocks.updateMemo).toHaveBeenLastCalledWith(1, { title: 'Atelier du jeudi', body: 'Écrit ici', replacing: 'conflict' });
    expect(mocks.baseRevisions.at(-1)).toBe(2);
    expect([stored.body, stored.revision]).toEqual(['Écrit ici', 3]);
    expect(conflictBanner()).toBeNull();
    // Saving goes on, on the revision just written.
    typeInBody('Écrit ici, suite');
    await settle(400);
    expect(stored.body).toBe('Écrit ici, suite');
    expect(mocks.baseRevisions.at(-1)).toBe(3);
  });

  it('« Prendre l’autre version » asks first, then shows the other version and saves on from it', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    typeInBody('Écrit ici');
    await settle(400);
    button('Prendre l’autre version')!.click();
    await settle();
    expect(dialogs.current?.title).toBe('Prendre l’autre version ?');
    dialogs.current!.resolve(false);
    await settle();
    expect(bodyText()).toBe('Écrit ici');
    expect(conflictBanner()).not.toBeNull();

    button('Prendre l’autre version')!.click();
    await settle();
    dialogs.current!.resolve(true);
    await settle();
    expect(bodyText()).toBe('Changé ailleurs');
    expect(conflictBanner()).toBeNull();
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    typeInBody('Changé ailleurs, puis ici');
    await settle(400);
    expect(stored.body).toBe('Changé ailleurs, puis ici');
    expect(mocks.baseRevisions.at(-1)).toBe(2);
  });

  it('leaving a note in conflict asks first, then writes nothing over the other version', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    typeInBody('Écrit ici');
    await settle(400);
    navigate('/notes');
    await settle();
    expect(dialogs.current?.title).toBe('Quitter sans enregistrer ?');
    expect(dialogs.current?.message).toContain('Cette note a été modifiée ailleurs');
    dialogs.current!.resolve(false);
    await settle();
    expect(router.route.path).toBe('/notes/1');
    navigate('/notes');
    await settle();
    dialogs.current!.resolve(true);
    await settle();
    expect(router.route.path).toBe('/notes');
    for (const c of components) await leave(c);
    expect(mocks.updateMemo).toHaveBeenCalledTimes(1);
    expect(mocks.deleteMemo).not.toHaveBeenCalled();
    expect(stored.body).toBe('Changé ailleurs');
  });

  it('a change parked while a character was composed is shown when the window comes back', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    expect(bodyText()).toBe('Un atelier court.');
    window.dispatchEvent(new Event('focus'));
    await settle();
    expect(bodyText()).toBe('Changé ailleurs');
    // Typing goes on from it, on its revision: no conflict.
    typeInBody('Changé ailleurs, puis ici');
    await settle(400);
    expect(mocks.baseRevisions).toEqual([2]);
    expect(stored.body).toBe('Changé ailleurs, puis ici');
    expect(conflictBanner()).toBeNull();
  });

  it('the window shown again (visibilitychange) shows a parked change too', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
    await settle();
    expect(bodyText()).toBe('Changé ailleurs');
  });

  it('a parked change is not shown over text typed since: the next save meets the conflict', async () => {
    await edit(1);
    await changedElsewhereWhileComposing('Changé ailleurs');
    typeInBody('Écrit ici');
    window.dispatchEvent(new Event('focus'));
    await settle();
    expect(bodyText()).toBe('Écrit ici');
    await settle(400);
    expect(conflictBanner()).not.toBeNull();
    expect(stored.body).toBe('Changé ailleurs');
  });

  it('a revision moved only by tags set while a save is on its way: the save is made again, no banner', async () => {
    await edit(1);
    // The tags change lands first (no event seen yet): the text stored is still the one shown.
    stored = { ...stored, tags: ['Cygne'], revision: 2 };
    typeInBody('Un atelier court, salle Nova');
    await settle(400);
    expect(mocks.baseRevisions).toEqual([1, 2]);
    expect([stored.body, stored.revision]).toEqual(['Un atelier court, salle Nova', 3]);
    expect(conflictBanner()).toBeNull();
  });

  it('a change of the note’s tags elsewhere is taken without a read: saving goes on without a conflict', async () => {
    await edit(1);
    stored = { ...stored, tags: ['Cygne'], revision: 2 };
    emitMemo(1, 'meta');
    await settle();
    expect(mocks.getMemo).toHaveBeenCalledTimes(1);
    typeInBody('Un atelier court, salle Nova');
    await settle(400);
    expect(mocks.baseRevisions).toEqual([2]);
    expect(conflictBanner()).toBeNull();
  });

  it('a meta change that skips a revision reads the note again before anything is written on it', async () => {
    await edit(1);
    // A body change whose event this editor has not seen, then a tags change.
    stored = { ...stored, body: 'Changé ailleurs', tags: ['Cygne'], revision: 3 };
    emitMemo(1, 'meta');
    await settle();
    expect(mocks.getMemo).toHaveBeenCalledTimes(2);
    expect(bodyText()).toBe('Changé ailleurs');
  });
});
