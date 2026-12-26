// #1097: the box of an item that starts with a reference to an action is that action's status.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { redo, redoDepth, undo, undoDepth } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import { Transaction } from '@codemirror/state';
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
  // The editor reads its text for 20 ms at most when it opens, and goes on later: on a busy machine the last
  // lines would have no box yet.
  forceParsing(view, doc.length, 5_000);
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
    expect(text()).toBe(`${item('x', 1)}\nfin`);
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

/** A tick has been answered and written. */
const settle = async () => {
  for (let i = 0; i < 6; i++) await flush();
};
const undoAll = () => {
  for (let i = 0; undoDepth(view!.state) && i < 400; i++) undo(view!);
};
const redoAll = () => {
  for (let i = 0; redoDepth(view!.state) && i < 400; i++) redo(view!);
};

/**
 * `now` is `then`, except for the characters in the boxes of actions, where a change says the
 * action's status.
 */
function expectSameBut(now: string, then: string, c: ReturnType<typeof core>, context = ''): void {
  const bare = (s: string) => s.replace(/\[[ x](?=\] \[a\d\])/g, '[?');
  expect(bare(now), context).toBe(bare(then));
  for (const m of now.matchAll(/\[([ x])\] \[a(\d)\]/g))
    if (then[m.index + 1] !== m[1]) expect(m[1], context).toBe(c.state.get(Number(m[2])) ? 'x' : ' ');
}

/** A typed or deleted line, apart from the one before in the history. */
let clock = 0;
const edit = (v: EditorView, from: number, to: number, insert: string, userEvent = 'input.type', after = 1000) =>
  v.dispatch({ changes: { from, to, insert }, userEvent, annotations: Transaction.time.of((clock += after)) });

describe('undo and redo after ticks', () => {
  it('leaves no character of a tick behind when the ticked line was deleted, then brought back', async () => {
    const c = core({ 1: false, 3: false });
    const start = [item(' ', 1), 'mot', '- [ ] ordinaire', 'fin'].join('\n');
    const v = make(start, c, start.length);
    await resolve(v, c, 1, 3);
    const line = (text: string) => v.state.doc.line(v.state.doc.toString().split('\n').findIndex((l) => l.includes(text)) + 1);
    const remove = (text: string) => edit(v, line(text).from, line(text).to + 1, '', 'delete');

    edit(v, line('ordinaire').to, line('ordinaire').to, `\n${item(' ', 3)}`);
    remove('mot');
    v.dispatch({ selection: { anchor: 0, head: v.state.doc.length } });
    modEnter();
    await settle();
    remove('[a3]');
    v.dispatch({ selection: { anchor: line('ordinaire').to } });
    modEnter();
    await settle();
    const top = text();

    undoAll();
    expectSameBut(text(), start, c);
    redoAll();
    expectSameBut(text(), top, c);
  });

  // A random play of the gestures, the same at every run.
  const rng = (seed: number) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  /** A whole line as the gestures leave it: any character astray breaks it. */
  const LINE = /^(?:(?:- |> 1\. )\[[ x]\] (?:\[a\d\]\(steno:action\/m1\/\d\)|ordinaire)(?: mot)*|\w*(?: mot)*)$/;

  it.each(Array.from({ length: 12 }, (_, i) => i))('random gestures, seed %i', async (seed) => {
    const random = rng(seed);
    const upTo = (n: number) => Math.floor(random() * n);
    const c = core({ 1: false, 2: true, 3: false, 4: false });
    const start = [item(' ', 1), item('x', 2), 'mot', '- [ ] ordinaire', item(' ', 9), '> 1. [ ] [a3](steno:action/m1/3)', 'fin'].join('\n');
    const v = make(start, c, start.length);
    await resolve(v, c, 1, 2, 3, 4, 9);
    const log: string[] = [];
    const check = () => {
      for (const l of text().split('\n')) expect(l, log.join('\n')).toMatch(LINE);
    };
    const gestures = ['item', 'item', 'delete', 'word', 'tick', 'tick', 'tick', 'all', 'undo', 'undo', 'redo', 'redo', 'live', 'annuler', 'fast'];
    for (let k = 0; k < 40; k++) {
      const line = v.state.doc.line(1 + upTo(v.state.doc.lines));
      const gesture = gestures[upTo(gestures.length)];
      // Some edits join the one before in the history, as quick typing does.
      const after = random() < 0.3 ? 100 : 1000;
      log.push(`${gesture} line ${line.number}`);
      // Mod-Enter on a line without a box inserts a line instead.
      const boxed = line.text.includes('[');
      if (gesture === 'item') {
        const added = [item(random() < 0.5 ? ' ' : 'x', 1 + upTo(4)), '- [ ] ordinaire', 'mot'][upTo(3)];
        edit(v, line.to, line.to, `\n${added}`, 'input.type', after);
      } else if (gesture === 'delete') edit(v, line.from, Math.min(v.state.doc.length, line.to + 1), '', 'delete', after);
      else if (gesture === 'word' && !line.text.startsWith('>')) edit(v, line.to, line.to, ' mot', 'input.type', after);
      else if ((gesture === 'tick' || gesture === 'fast') && boxed) {
        v.dispatch({ selection: { anchor: line.to } });
        modEnter();
        // Typing, sometimes undone, before the tick is answered.
        if (gesture === 'fast') {
          edit(v, 0, 0, 'mot\n', 'input.type', after);
          if (random() < 0.5) undo(v);
        }
      } else if (gesture === 'all') {
        v.dispatch({ selection: { anchor: 0, head: v.state.doc.length } });
        if (v.state.doc.toString().includes('[')) modEnter();
      } else if (gesture === 'undo') undo(v);
      else if (gesture === 'redo') redo(v);
      else if (gesture === 'live') {
        const id = 1 + upTo(4);
        c.state.set(id, !c.state.get(id));
        await resolve(v, c, id);
      } else if (gesture === 'annuler') toasts.list.find((t) => t.action)?.action?.run();
      await settle();
      check();
    }
    redoAll();
    check();
    const top = text();
    undoAll();
    check();
    expectSameBut(text(), start, c, log.join('\n'));
    redoAll();
    check();
    expectSameBut(text(), top, c, log.join('\n'));
  });
});
