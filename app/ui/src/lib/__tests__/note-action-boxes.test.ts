// #1097: the box of an item that starts with a reference to an action is that action's status.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { redo, undo } from '@codemirror/commands';
import { runScopeHandlers, type EditorView } from '@codemirror/view';
import { createNoteEditor } from '../editor/noteEditor';
import { references, setResolved, type ReferenceHost } from '../editor/references';
import { toasts } from '../ui.svelte';
import type { LinkRef, ResolvedLink } from '../types';

const status = vi.hoisted(() => ({ calls: [] as [number, string][] }));
vi.mock('../api', async (original) => {
  const real = await original<typeof import('../api')>();
  return { ...real, api: { ...real.api, setActionStatus: async (id: number, s: string) => void status.calls.push([id, s]) } };
});

let view: EditorView | undefined;
afterEach(() => {
  view?.destroy();
  view = undefined;
  document.body.innerHTML = '';
  status.calls.length = 0;
  toasts.list.splice(0);
});

const flush = () => new Promise((r) => setTimeout(r, 0));

/** The actions the fake core holds: `done` by id; an id it does not know is gone. */
function core(done: Record<number, boolean>, over: Partial<ReferenceHost> = {}) {
  const state = new Map(Object.entries(done).map(([k, v]) => [Number(k), v]));
  const answer = (r: LinkRef): ResolvedLink => {
    const id = Number(r.target.split('/')[1]);
    const found = r.kind === 'action' && state.has(id);
    return {
      kind: r.kind,
      target: r.target,
      status: found ? 'found' : 'not_in_report',
      title: found ? `Action ${id}` : null,
      date: null,
      meeting_id: 'm1',
      segment_id: null,
      person_key: null,
      confidential: false,
      ...(found ? { done: state.get(id) } : {}),
    };
  };
  const host: ReferenceHost = {
    resolve: vi.fn(async (links: LinkRef[]) => links.map(answer)),
    find: vi.fn(async () => []),
    createNote: vi.fn(async () => null),
    open: vi.fn(),
    picked: vi.fn(),
    setActionStatus: vi.fn(async (id: number, value: boolean) => {
      if (state.has(id)) state.set(id, value);
    }),
    ...over,
  };
  return { host, state, answer };
}

function make(doc: string, c: ReturnType<typeof core>, cursor = 0): EditorView {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: '',
    onChange: () => {},
    onBlur: () => {},
    openLink: () => {},
    extensions: [references(c.host)],
  });
  view.dispatch({ selection: { anchor: cursor } });
  return view;
}

/** Makes the editor's resolutions known, as its resolver would. */
async function resolve(v: EditorView, c: ReturnType<typeof core>, ...ids: number[]) {
  v.dispatch({ effects: setResolved.of(ids.map((id) => c.answer({ kind: 'action', target: `m1/${id}` }))) });
}

const boxes = () => [...document.querySelectorAll<HTMLInputElement>('input.cm-task')];
const text = () => view!.state.doc.toString();
const modEnter = () =>
  runScopeHandlers(view!, new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, ctrlKey: false }), 'editor') ||
  runScopeHandlers(view!, new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true }), 'editor');

const item = (mark: string, id: number, after = '') => `- [${mark}] [a${id}](steno:action/m1/${id})${after}`;

describe('which boxes are an action’s', () => {
  it('takes the items that start with an action, not those that mention one further on', async () => {
    const c = core({ 1: true });
    const doc = [item(' ', 1, ' avant vendredi'), '- [ ] relire avant [a1](steno:action/m1/1)', '- [ ] [r](steno:meeting/m1)'].join('\n');
    const v = make(doc, c, doc.length);
    await resolve(v, c, 1);
    expect(boxes().map((b) => b.checked)).toEqual([true, false, false]);
  });

  it('works in a quote and a numbered list', async () => {
    const c = core({ 1: true });
    const v = make('> 1. [ ] [a](steno:action/m1/1)\n\nfin', c);
    await resolve(v, c, 1);
    expect(boxes().map((b) => b.checked)).toEqual([true]);
  });
});

describe('what the box shows', () => {
  it('shows the live status over the character, without changing the text', async () => {
    const c = core({ 1: true, 2: false });
    const doc = `${item(' ', 1)}\n${item('x', 2)}\nfin`;
    const v = make(doc, c, doc.length);
    await resolve(v, c, 1, 2);
    expect(boxes().map((b) => b.checked)).toEqual([true, false]);
    expect(text()).toBe(doc);
  });

  it('keeps the box on the caret’s line, where the raw box would contradict it', async () => {
    const c = core({ 1: true });
    const v = make(item(' ', 1), c);
    v.focus();
    await resolve(v, c, 1);
    v.dispatch({ selection: { anchor: 2 } });
    expect(boxes().map((b) => b.checked)).toEqual([true]);
  });

  it('shows the character of a gone action in a disabled box that says why', async () => {
    const c = core({});
    const doc = `${item('x', 9)}\nfin`;
    const v = make(doc, c, doc.length);
    await resolve(v, c, 9);
    const [box] = boxes();
    expect([box.checked, box.disabled]).toEqual([true, true]);
    expect(box.title).toBe('Plus dans le compte rendu');
    expect(box.getAttribute('aria-label')).toContain('Plus dans le compte rendu');
  });
});

describe('ticking', () => {
  it('writes the status first, then the character, outside the undo history', async () => {
    const c = core({ 1: false });
    const v = make('', c);
    v.dispatch({ changes: { from: 0, insert: `${item(' ', 1)}\nfin` }, userEvent: 'input.type' });
    await resolve(v, c, 1);
    boxes()[0].click();
    expect(text().startsWith('- [ ]')).toBe(true);
    await flush();
    expect(c.host.setActionStatus).toHaveBeenCalledWith(1, true);
    expect(text().startsWith('- [x]')).toBe(true);
    expect(boxes()[0].checked).toBe(true);
    // ⌘Z undoes the typing, not the tick, and leaves nothing of the box behind.
    undo(v);
    expect(text()).toBe('');
    redo(v);
    expect(text()).toBe(`${item(' ', 1)}\nfin`);
    undo(v);
    expect(text()).toBe('');
  });

  it('offers « Annuler », which gives the action and the character back', async () => {
    const c = core({ 1: false });
    const v = make(`${item(' ', 1)}\nfin`, c);
    await resolve(v, c, 1);
    boxes()[0].click();
    await flush();
    const toast = toasts.list.find((t) => t.action?.label === 'Annuler');
    expect(toast).toBeDefined();
    c.state.set(1, false);
    toast!.action!.run();
    await flush();
    await flush();
    expect(status.calls).toEqual([[1, 'open']]);
    expect(text().startsWith('- [ ]')).toBe(true);
    expect(boxes()[0].checked).toBe(false);
  });

  it('keeps the box and the text when the core refuses, and says why', async () => {
    const c = core({ 1: false }, { setActionStatus: vi.fn(async () => Promise.reject(new Error('refusé'))) });
    const v = make(`${item(' ', 1)}\nfin`, c);
    await resolve(v, c, 1);
    boxes()[0].click();
    await flush();
    expect(text().startsWith('- [ ]')).toBe(true);
    expect(boxes()[0].checked).toBe(false);
    expect(toasts.list.map((t) => t.text).join()).toContain('refusé');
    expect(toasts.list.some((t) => t.action?.label === 'Annuler')).toBe(false);
  });

  it('leaves the text when the action went away meanwhile', async () => {
    const c = core({ 1: false });
    const v = make(`${item(' ', 1)}\nfin`, c);
    await resolve(v, c, 1);
    c.state.delete(1);
    boxes()[0].click();
    await flush();
    expect(text().startsWith('- [ ]')).toBe(true);
    expect(boxes()[0].disabled).toBe(true);
  });

  it('ticks from the keyboard, several lines at once, ordinary boxes with them', async () => {
    const c = core({ 1: false, 2: true });
    const doc = `${item(' ', 1)}\n${item(' ', 2)}\n- [ ] ordinaire`;
    const v = make(doc, c);
    await resolve(v, c, 1, 2);
    v.dispatch({ selection: { anchor: 0, head: doc.length } });
    expect(modEnter()).toBe(true);
    await flush();
    // Action 2 is done already: not written again; its character follows the gesture.
    expect(c.host.setActionStatus).toHaveBeenCalledTimes(1);
    expect(text()).toBe(`${item('x', 1)}\n${item('x', 2)}\n- [x] ordinaire`);
    expect(modEnter()).toBe(true);
    await flush();
    expect([c.state.get(1), c.state.get(2)]).toEqual([false, false]);
    expect(text()).toBe(`${item(' ', 1)}\n${item(' ', 2)}\n- [ ] ordinaire`);
  });

  it('ticks with the caret at the end of the item, and opens from inside the reference', async () => {
    const c = core({ 1: false });
    const v = make(item(' ', 1), c, item(' ', 1).length);
    await resolve(v, c, 1);
    modEnter();
    await flush();
    expect(c.state.get(1)).toBe(true);
    expect(c.host.open).not.toHaveBeenCalled();
    v.dispatch({ selection: { anchor: 10 } });
    modEnter();
    await flush();
    expect(c.host.open).toHaveBeenCalledOnce();
    expect(c.state.get(1)).toBe(true);
  });

  it('asks what it does not know yet before ticking', async () => {
    const c = core({ 1: true });
    const v = make(`${item(' ', 1)}\nfin`, c);
    boxes()[0].click();
    await flush();
    await flush();
    expect(c.state.get(1)).toBe(false);
  });

  it('writes nothing when the text moved while it asked what it did not know', async () => {
    const c = core({ 1: false });
    const v = make(`${item(' ', 1)}\n- [ ] ordinaire`, c);
    v.dispatch({ selection: { anchor: 0, head: v.state.doc.length } });
    modEnter();
    v.dispatch({ changes: { from: 0, insert: 'Avant\n' } });
    await flush();
    await flush();
    expect(text()).toBe(`Avant\n${item(' ', 1)}\n- [ ] ordinaire`);
  });

  it('writes the character of the boxes ticked only, not of another box of the action', async () => {
    const c = core({ 1: false });
    const v = make(`${item(' ', 1)}\n${item(' ', 1)}\nfin`, c);
    await resolve(v, c, 1);
    boxes()[0].click();
    await flush();
    boxes()[1].click();
    await flush();
    expect(c.state.get(1)).toBe(false);
    expect(text()).toBe(`${item('x', 1)}\n${item(' ', 1)}\nfin`);
  });

  it('does not write a character typed by hand to the action', async () => {
    const c = core({ 1: false });
    const v = make(`${item(' ', 1)}\nfin`, c);
    await resolve(v, c, 1);
    v.dispatch({ changes: { from: 3, to: 4, insert: 'x' }, userEvent: 'input.type' });
    await flush();
    expect(c.host.setActionStatus).not.toHaveBeenCalled();
    expect(boxes()[0].checked).toBe(false);
  });
});

describe('without a host that writes statuses (a meeting’s notepad)', () => {
  it('leaves the box an ordinary one', async () => {
    const c = core({ 1: true }, { setActionStatus: undefined });
    const v = make(`${item(' ', 1)}\nfin`, c, 0);
    await resolve(v, c, 1);
    expect(boxes()[0].checked).toBe(false);
    boxes()[0].click();
    expect(text().startsWith('- [x]')).toBe(true);
  });
});
