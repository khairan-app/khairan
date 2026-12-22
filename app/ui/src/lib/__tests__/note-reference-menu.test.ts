import { afterEach, describe, expect, it, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { LanguageSupport } from '@codemirror/language';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { completionStatus, currentCompletions, startCompletion } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import { createNoteEditor } from '../editor/noteEditor';
import { references, type ReferenceHost } from '../editor/references';
import { noteAutocomplete } from '../editor/completion';
import { referenceTrigger } from '../editor/referenceMenu';
import { REFERENCE_SCAN, TRIGGER_SCAN } from '../editor/linkMatch';
import type { LinkTarget, ResolvedLink } from '../types';

const SIX = ['meeting', 'extract', 'person', 'project', 'action', 'decision'];

const target = (over: Partial<LinkTarget> & Pick<LinkTarget, 'kind' | 'target' | 'title'>): LinkTarget => ({
  date: null,
  meeting: null,
  project_id: null,
  project: null,
  confidential: false,
  ...over,
});

function host(over: Partial<ReferenceHost> = {}): ReferenceHost {
  return {
    resolve: vi.fn(() => new Promise<ResolvedLink[]>(() => {})),
    find: vi.fn(async () => []),
    createNote: vi.fn(async () => null),
    open: vi.fn(),
    picked: vi.fn(),
    ...over,
  };
}

const views: EditorView[] = [];
function editor(doc: string, h: ReferenceHost = host(), cursor = doc.length): EditorView {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  const view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: '',
    onChange: () => {},
    onBlur: () => {},
    openLink: () => {},
    extensions: [references(h), noteAutocomplete(h)],
  });
  views.push(view);
  view.dispatch({ selection: { anchor: cursor } });
  return view;
}
afterEach(() => {
  while (views.length) views.pop()?.destroy();
  document.body.innerHTML = '';
});

// Past the query delay, the source's answer and CodeMirror's `interactionDelay` (75 ms), after
// which Enter accepts the selected option.
const tick = () => new Promise((r) => setTimeout(r, 250));
const settle = () => new Promise((r) => setTimeout(r, 20));

function key(view: EditorView, k: string, mods: KeyboardEventInit = {}): KeyboardEvent {
  const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...mods });
  view.contentDOM.dispatchEvent(ev);
  return ev;
}

async function open(view: EditorView) {
  startCompletion(view);
  await tick();
}

const labels = (view: EditorView) => currentCompletions(view.state).map((o) => o.label);

/** Deletes `n` units before the cursor as Backspace does (`delete.backward`). */
function backspace(view: EditorView, n: number) {
  const at = view.state.selection.main.head;
  view.dispatch({ changes: { from: at - n, to: at }, selection: { anchor: at - n }, userEvent: 'delete.backward' });
}

/** Types `text` at the cursor as the keyboard does (`input.type`). */
function type(view: EditorView, text: string) {
  const at = view.state.selection.main.head;
  view.dispatch({ changes: { from: at, insert: text }, selection: { anchor: at + text.length }, userEvent: 'input.type' });
}

function trigger(doc: string, pos = doc.length) {
  const state = EditorState.create({ doc, extensions: [new LanguageSupport(markdownLanguage)] });
  return referenceTrigger(state, pos);
}

describe('referenceTrigger', () => {
  it('detects [[ and @ only where a reference can start', () => {
    expect(trigger('[[bud')).toEqual({ mark: '[[', from: 0, query: 'bud' });
    expect(trigger('Voir [[')).toEqual({ mark: '[[', from: 5, query: '' });
    expect(trigger('(@ines')).toEqual({ mark: '@', from: 1, query: 'ines' });
    expect(trigger('@')).toEqual({ mark: '@', from: 0, query: '' });
    expect(trigger('avec @Inès Garnier')).toEqual({ mark: '@', from: 5, query: 'Inès Garnier' });
    expect(trigger('ines@exemple.org')).toBeNull();
    expect(trigger('rdv @ 10h')).toBeNull();
    expect(trigger('`@x`')).toBeNull();
    expect(trigger('[a](steno:note/1)@')).toBeNull();
    // Inside inline code, a fenced block and an existing reference's label.
    expect(trigger('`code @x` fin', 8)).toBeNull();
    expect(trigger('```\n@ines\n```', 9)).toBeNull();
    expect(trigger('[Voir @ines](steno:note/1)', 11)).toBeNull();
  });

  it('a [[ trigger is found at the end of a 1 MiB single line', () => {
    const long = 'a'.repeat(1 << 20);
    const doc = `${long} [[bud`;
    const state = EditorState.create({ doc, extensions: [new LanguageSupport(markdownLanguage)] });
    const slice = vi.spyOn(state, 'sliceDoc');
    expect(referenceTrigger(state, doc.length)).toEqual({ mark: '[[', from: long.length + 1, query: 'bud' });
    // Only a window around the cursor is read, never the whole line.
    expect(Math.max(...slice.mock.results.map((r) => String(r.value).length))).toBeLessThanOrEqual(2 * REFERENCE_SCAN);
    expect(trigger(`${long} @ines`)).toEqual({ mark: '@', from: long.length + 1, query: 'ines' });
  });

  it('an @ preceded by a letter is not a trigger, even far into a long line', () => {
    const long = 'a'.repeat(100_000);
    expect(trigger(`${long}x@ines`)).toBeNull();
    expect(trigger(`${long} @ines`)).toEqual({ mark: '@', from: long.length + 1, query: 'ines' });
    // A query of astral characters (60 at most, so up to 120 units) can put the @ first in the
    // window read before the cursor, where `^` matches: the letter before it still counts. (V8
    // stops this pattern near 62 units anyway; JavaScriptCore, the macOS app's engine, may not.)
    const query = '😀'.repeat(21) + 'b'.repeat(21);
    expect(1 + query.length).toBe(TRIGGER_SCAN);
    expect(trigger(`${long}x@${query}`)).toBeNull();
    // Inside an existing reference far into the line.
    const ref = `${long} [Voir @ines](steno:note/1)`;
    expect(trigger(ref, long.length + 11)).toBeNull();
  });
});

describe('reference menu', () => {
  it('asks notes for [[ and the six other kinds for @', async () => {
    const h = host();
    await open(editor('[[bud', h));
    expect(h.find).toHaveBeenLastCalledWith('bud', ['note']);
    await open(editor('Avec @ines', h));
    expect(h.find).toHaveBeenLastCalledWith('ines', SIX);
  });

  it('inserts an escaped label', async () => {
    const h = host({ find: vi.fn(async () => [target({ kind: 'note', target: '7', title: 'Budget [v2]' })]) });
    const view = editor('[[bud', h);
    await open(view);
    expect(labels(view)).toEqual(['Budget [v2]', 'Créer la note « bud »']);
    expect(key(view, 'Enter').defaultPrevented).toBe(true);
    const text = '[Budget \\[v2\\]](steno:note/7)';
    expect(view.state.doc.toString()).toBe(text);
    expect(view.state.selection.main.head).toBe(text.length);
    expect(h.picked).not.toHaveBeenCalled();
  });

  it('inserts [[Name]] for a note of the same linked folder (#1279)', async () => {
    const view = editor('Voir [[bud', host({ find: vi.fn(async () => [target({ kind: 'note', target: '7', title: 'Budget', wikilink: 'Plans/Budget' })]) }));
    await open(view);
    key(view, 'Enter');
    expect(view.state.doc.toString()).toBe('Voir [[Plans/Budget]]');
    expect(view.state.selection.main.head).toBe(view.state.doc.length);
  });

  it('inserts a title with a newline as one line', async () => {
    const h = host({ find: vi.fn(async () => [target({ kind: 'note', target: '7', title: 'Budget\n  Cygne ' })]) });
    const view = editor('[[bud', h);
    await open(view);
    key(view, 'Enter');
    expect(view.state.doc.toString()).toBe('[Budget Cygne](steno:note/7)');
  });

  it('says the kind of each option to assistive technology', async () => {
    const h = host({
      find: vi.fn(async () => [
        target({ kind: 'meeting', target: 'm1', title: 'Cygne' }),
        target({ kind: 'project', target: '3', title: 'Cygne' }),
      ]),
    });
    const view = editor('@cyg', h);
    await open(view);
    const kinds = [...view.dom.querySelectorAll('.cm-completionKind')];
    expect(kinds.map((k) => k.getAttribute('role'))).toEqual(['img', 'img']);
    expect(kinds.map((k) => k.getAttribute('aria-label'))).toEqual(['Réunion', 'Projet']);
    expect(kinds.some((k) => k.hasAttribute('aria-hidden'))).toBe(false);
  });

  it('offers « Créer la note « Nouvelle note » » and inserts it where it was typed', async () => {
    let done: (id: number | null) => void = () => {};
    const created = new Promise<number | null>((r) => (done = r));
    const h = host({ createNote: vi.fn(() => created) });
    const view = editor('Intro\n[[Nouvelle note', h);
    await open(view);
    expect(labels(view)).toEqual(['Créer la note « Nouvelle note »']);
    key(view, 'Enter');
    expect(h.createNote).toHaveBeenCalledWith('Nouvelle note');
    expect(completionStatus(view.state)).toBeNull();
    // The user types elsewhere before the note exists.
    view.dispatch({ changes: { from: 0, insert: 'Début ' }, selection: { anchor: 6 } });
    done(9);
    await settle();
    expect(view.state.doc.toString()).toBe('Début Intro\n[Nouvelle note](steno:note/9)');
    expect(view.state.selection.main.head).toBe(6);
    expect(h.open).not.toHaveBeenCalled();
  });

  it('a note created after the editor is destroyed hands its reference to the host, in the last text', async () => {
    let done: (id: number | null) => void = () => {};
    const h = host({ createNote: vi.fn(() => new Promise<number | null>((r) => (done = r))), createdAfterClose: vi.fn() });
    const view = editor('Intro\n[[Nouvelle note', h);
    await open(view);
    key(view, 'Enter');
    view.dispatch({ changes: { from: 0, insert: 'Début ' } });
    views.splice(views.indexOf(view), 1);
    view.destroy();
    done(9);
    await settle();
    expect(h.createdAfterClose).toHaveBeenCalledExactlyOnceWith('Début Intro\n[Nouvelle note](steno:note/9)', 9);
    expect(view.state.doc.toString()).toBe('Début Intro\n[[Nouvelle note');
  });

  it('a creation that fails after the editor is destroyed hands nothing to the host', async () => {
    let done: (id: number | null) => void = () => {};
    const h = host({ createNote: vi.fn(() => new Promise<number | null>((r) => (done = r))), createdAfterClose: vi.fn() });
    const view = editor('[[Nouvelle note', h);
    await open(view);
    key(view, 'Enter');
    views.splice(views.indexOf(view), 1);
    view.destroy();
    done(null);
    await settle();
    expect(h.createdAfterClose).not.toHaveBeenCalled();
  });

  it('does not offer creation for @ or when a note has that exact title', async () => {
    const view = editor('@Nouvelle');
    await open(view);
    expect(completionStatus(view.state)).toBeNull();

    const exact = host({ find: vi.fn(async () => [target({ kind: 'note', target: '3', title: 'Budget Cygne' })]) });
    const v2 = editor('[[budget cygne', exact);
    await open(v2);
    expect(labels(v2)).toEqual(['Budget Cygne']);

    // A loose match never hides creation.
    const loose = host({ find: vi.fn(async () => [target({ kind: 'note', target: '4', title: 'Budget Cygne 2' })]) });
    const v3 = editor('[[budget cygne', loose);
    await open(v3);
    expect(labels(v3)).toEqual(['Budget Cygne 2', 'Créer la note « budget cygne »']);

    // An empty query offers no creation.
    const v4 = editor('[[');
    await open(v4);
    expect(completionStatus(v4.state)).toBeNull();
  });

  it('tells the host when a confidential target is picked', async () => {
    const meeting = target({
      kind: 'meeting',
      target: 'm1',
      title: 'Point budget Cygne',
      date: '2026-03-12T09:00:00Z',
      project: 'Cygne',
      confidential: true,
    });
    const h = host({ find: vi.fn(async () => [meeting]) });
    const view = editor('Voir @point', h);
    await open(view);
    const option = currentCompletions(view.state)[0];
    expect(option.detail).toContain('Cygne');
    expect(view.dom.querySelector('.cm-completionLock')?.getAttribute('aria-label')).toBe('Confidentiel');
    key(view, 'Enter');
    expect(view.state.doc.toString()).toBe('Voir [Point budget Cygne](steno:meeting/m1)');
    expect(h.picked).toHaveBeenCalledWith(meeting);
  });

  it('switches the filter with Alt-ArrowRight and asks again', async () => {
    const h = host({ find: vi.fn(async () => [target({ kind: 'note', target: '1', title: 'Budget Cygne' })]) });
    const view = editor('[[bud', h);
    await open(view);
    expect(h.find).toHaveBeenLastCalledWith('bud', ['note']);

    const bar = view.dom.querySelector('[role="toolbar"]');
    expect(bar?.getAttribute('aria-label')).toBe('Types de référence');
    const buttons = [...(bar?.querySelectorAll('button') ?? [])];
    expect(buttons.map((b) => b.textContent)).toEqual([
      'Tout',
      'Réunions',
      'Extraits',
      'Personnes',
      'Projets',
      'Actions',
      'Décisions',
      'Notes',
    ]);
    const pressed = () => [...(view.dom.querySelectorAll('[role="toolbar"] button[aria-pressed="true"]') ?? [])].map((b) => b.textContent);
    expect(pressed()).toEqual(['Notes']);

    expect(key(view, 'ArrowRight', { altKey: true }).defaultPrevented).toBe(true);
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', SIX);
    expect(pressed()).toEqual(['Tout']);

    key(view, 'ArrowRight', { altKey: true });
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', ['meeting']);

    key(view, 'ArrowLeft', { altKey: true });
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', SIX);

    // A click on a button chooses its kind.
    const people = [...view.dom.querySelectorAll('[role="toolbar"] button')].find((b) => b.textContent === 'Personnes');
    const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    people?.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    (people as HTMLButtonElement | undefined)?.click();
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', ['person']);

    // Closed menu: the keys are left to the editor's own bindings.
    key(view, 'Escape');
    const calls = vi.mocked(h.find).mock.calls.length;
    key(view, 'ArrowRight', { altKey: true });
    await tick();
    expect(completionStatus(view.state)).toBeNull();
    expect(h.find).toHaveBeenCalledTimes(calls);
  });

  it('keeps the filters usable when the chosen kind has no result', async () => {
    const h = host({
      find: vi.fn(async (_query: string, kinds: string[]) =>
        kinds.includes('decision') && kinds.length === 1
          ? []
          : kinds.map((kind, i) => target({ kind: kind as LinkTarget['kind'], target: `${i + 1}`, title: `Budget ${kind}` })),
      ),
    });
    const view = editor('[[bud', h);
    view.focus();
    await settle();
    await open(view);
    const button = (label: string) =>
      [...view.dom.querySelectorAll<HTMLButtonElement>('[role="toolbar"] button')].find((b) => b.textContent === label);
    const pressed = () => [...view.dom.querySelectorAll('[role="toolbar"] button[aria-pressed="true"]')].map((b) => b.textContent);

    button('Décisions')?.click();
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', ['decision']);
    expect(completionStatus(view.state)).toBeNull();
    // No list, but the bar stays, with the empty choice pressed.
    expect(pressed()).toEqual(['Décisions']);

    expect(key(view, 'ArrowLeft', { altKey: true }).defaultPrevented).toBe(true);
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('bud', ['action']);
    expect(labels(view)).toEqual(['Budget action']);

    button('Décisions')?.click();
    await tick();
    expect(completionStatus(view.state)).toBeNull();
    button('Notes')?.click();
    await tick();
    expect(labels(view)).toEqual(['Budget note', 'Créer la note « bud »']);

    // Escape on an empty choice hides the bar and goes back to the default filter.
    button('Décisions')?.click();
    await tick();
    expect(key(view, 'Escape').defaultPrevented).toBe(true);
    expect(view.dom.querySelector('[role="toolbar"]')).toBeNull();
    expect(view.hasFocus).toBe(true);
    await open(view);
    expect(h.find).toHaveBeenLastCalledWith('bud', ['note']);
  });

  it('typing one more letter after [[ does not ask the core again when the list was complete', async () => {
    const h = host({
      find: vi.fn(async () => [
        target({ kind: 'note', target: '1', title: 'Point budget Cygne' }),
        target({ kind: 'note', target: '2', title: 'Budget Nova' }),
      ]),
    });
    const view = editor('[[budget', h);
    await open(view);
    expect(h.find).toHaveBeenCalledTimes(1);
    expect(labels(view)).toEqual(['Point budget Cygne', 'Budget Nova', 'Créer la note « budget »']);
    type(view, ' ');
    type(view, 'c');
    await tick();
    expect(h.find).toHaveBeenCalledTimes(1);
    expect(labels(view)).toEqual(['Point budget Cygne', 'Créer la note « budget c »']);
    type(view, 'ygne');
    await tick();
    expect(h.find).toHaveBeenCalledTimes(1);
    expect(labels(view)).toEqual(['Point budget Cygne', 'Créer la note « budget cygne »']);
    // Back to a query that still extends the core's one: narrowed again from its answer.
    backspace(view, 1);
    await tick();
    expect(h.find).toHaveBeenCalledTimes(1);
    expect(labels(view)).toEqual(['Point budget Cygne', 'Créer la note « budget cygn »']);
    // Shorter than the core's query: only the core knows.
    backspace(view, 6);
    await tick();
    expect(h.find).toHaveBeenCalledTimes(2);
    expect(h.find).toHaveBeenLastCalledWith('budge', ['note']);
  });

  it('offers creation in a narrowed list as in the core answer', async () => {
    const h = host({
      find: vi.fn(async () => [
        target({ kind: 'note', target: '1', title: 'Budget Nova' }),
        target({ kind: 'note', target: '2', title: 'Budget Nova 2' }),
        target({ kind: 'note', target: '3', title: 'Budget Cygne' }),
      ]),
    });
    const view = editor('[[budget', h);
    await open(view);
    type(view, ' nov');
    await tick();
    expect(labels(view)).toEqual(['Budget Nova', 'Budget Nova 2', 'Créer la note « budget nov »']);
    // A note with exactly that title: no creation.
    type(view, 'a');
    await tick();
    expect(h.find).toHaveBeenCalledTimes(1);
    expect(labels(view)).toEqual(['Budget Nova', 'Budget Nova 2']);
  });

  it('asks the core again when its list was cut at the limit', async () => {
    const many = Array.from({ length: 20 }, (_, i) => target({ kind: 'note', target: `${i + 1}`, title: `Budget ${i + 1}` }));
    const h = host({ find: vi.fn(async () => many) });
    const view = editor('[[budget', h);
    await open(view);
    type(view, ' 1');
    await tick();
    expect(h.find).toHaveBeenCalledTimes(2);
    expect(h.find).toHaveBeenLastCalledWith('budget 1', ['note']);
  });

  it('narrows the answer of the filter in effect', async () => {
    const h = host({
      find: vi.fn(async (_query: string, kinds: string[]) =>
        kinds.length === 1
          ? [target({ kind: 'note', target: '1', title: 'Budget Cygne' })]
          : [target({ kind: 'meeting', target: 'm1', title: 'Budget Cygne réunion' })],
      ),
    });
    const view = editor('[[budget', h);
    await open(view);
    key(view, 'ArrowRight', { altKey: true });
    await tick();
    expect(h.find).toHaveBeenLastCalledWith('budget', SIX);
    const calls = vi.mocked(h.find).mock.calls.length;
    type(view, ' c');
    await tick();
    expect(h.find).toHaveBeenCalledTimes(calls);
    expect(labels(view)).toEqual(['Budget Cygne réunion']);
  });

  it('slash and reference sources coexist', async () => {
    const h = host({ find: vi.fn(async () => [target({ kind: 'person', target: 'ines-garnier', title: 'Inès Garnier' })]) });
    const view = editor('/', h);
    await open(view);
    expect(labels(view)).toContain('Titre 1');
    expect(h.find).not.toHaveBeenCalled();

    view.dispatch({ changes: { from: 0, to: 1, insert: '@in' }, selection: { anchor: 3 } });
    await open(view);
    expect(labels(view)).toEqual(['Inès Garnier']);
  });

  it('Escape closes the reference menu and keeps the focus', async () => {
    const h = host({ find: vi.fn(async () => [target({ kind: 'note', target: '1', title: 'Budget Cygne' })]) });
    const view = editor('[[bud', h);
    view.focus();
    await settle();
    await open(view);
    expect(completionStatus(view.state)).toBe('active');
    expect(key(view, 'Escape').defaultPrevented).toBe(true);
    expect(completionStatus(view.state)).toBeNull();
    expect(view.dom.querySelector('[role="toolbar"]')).toBeNull();
    expect(view.hasFocus).toBe(true);
  });
});
