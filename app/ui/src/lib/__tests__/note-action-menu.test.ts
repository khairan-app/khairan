// #1097: the two `/` entries that insert actions as a list of boxes.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { undo } from '@codemirror/commands';
import { acceptCompletion, currentCompletions, startCompletion } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import { noteAutocomplete } from '../editor/completion';
import { createNoteEditor } from '../editor/noteEditor';
import { references, type ReferenceHost } from '../editor/references';
import { toasts } from '../ui.svelte';
import type { Action, LinkRef, LinkTarget, ResolvedLink } from '../types';

let view: EditorView | undefined;
afterEach(() => {
  view?.destroy();
  view = undefined;
  document.body.innerHTML = '';
  toasts.list.splice(0);
});

const wait = () => new Promise((r) => setTimeout(r, 250));

type Given = Partial<Action> & { id: number; secret?: boolean };
const action = (a: Given): Action & { secret?: boolean } =>
  ({ meeting_id: 'm1', owner: 'Moi', text: `Action ${a.id}`, due: null, status: 'open', ...a }) as Action & { secret?: boolean };

const meeting = (over: Partial<LinkTarget> = {}): LinkTarget => ({
  kind: 'meeting',
  target: 'm1',
  title: 'Point Cygne',
  date: null,
  meeting: null,
  project_id: null,
  project: null,
  confidential: false,
  ...over,
});

function host(actions: Given[], over: Partial<ReferenceHost> = {}): ReferenceHost {
  const all = actions.map(action);
  return {
    resolve: vi.fn(async (links: LinkRef[]) =>
      links.map((l): ResolvedLink => {
        const a = all.find((x) => `${x.meeting_id}/${x.id}` === l.target)!;
        return { kind: l.kind, target: l.target, status: 'found', title: a.text, date: null, meeting_id: a.meeting_id, segment_id: null, person_key: null, confidential: !!a.secret, done: a.status === 'done' };
      }),
    ),
    find: vi.fn(async () => [meeting()]),
    createNote: vi.fn(async () => null),
    open: vi.fn(),
    picked: vi.fn(),
    setActionStatus: vi.fn(async () => null),
    confidential: () => false,
    meetingActions: vi.fn(async () => all),
    openActions: vi.fn(async () => all.filter((a) => a.status === 'open')),
    ...over,
  };
}

function make(h: ReferenceHost, doc = ''): EditorView {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: '',
    onChange: () => {},
    onBlur: () => {},
    openLink: () => {},
    extensions: [noteAutocomplete(h), references(h)],
  });
  view.dispatch({ selection: { anchor: doc.length } });
  view.focus();
  return view;
}

/** Types `text` and opens the menu on it. */
async function type(v: EditorView, text: string) {
  v.dispatch({ changes: { from: v.state.doc.length, insert: text }, selection: { anchor: v.state.doc.length + text.length }, userEvent: 'input.type' });
  startCompletion(v);
  await wait();
}

const labels = () => currentCompletions(view!.state).map((c) => c.label);
const text = () => view!.state.doc.toString();
const said = () => toasts.list.map((t) => t.text).join('\n');
const line = (mark: string, id: number) => `- [${mark}] [Action ${id}](steno:action/m1/${id})`;

async function mine(h: ReferenceHost, before = '') {
  const v = make(h, before);
  await type(v, '/mes');
  expect(labels()).toEqual(['Mes actions ouvertes']);
  acceptCompletion(v);
  await wait();
  return v;
}

describe('the entries', () => {
  it('are offered where boxes are statuses, not in a meeting’s notepad', async () => {
    const v = make(host([]));
    await type(v, '/actions');
    expect(labels()).toEqual(['Actions de la réunion…', 'Mes actions ouvertes']);
    v.destroy();
    const notepad = make(host([], { setActionStatus: undefined }));
    await type(notepad, '/actions');
    expect(labels()).toEqual([]);
  });
});

describe('« Actions de la réunion… »', () => {
  async function pick(h: ReferenceHost) {
    const v = make(h, 'Semaine\n');
    await type(v, '/actions');
    acceptCompletion(v);
    await wait();
    expect(document.querySelector('.cm-reference-filter')?.textContent).toBe('Actions de quelle réunion ?');
    expect(labels()).toEqual(['Point Cygne']);
    acceptCompletion(v);
    await wait();
    return v;
  }

  it('inserts the actions of the meeting picked, done ones ticked, in one undo step', async () => {
    const h = host([{ id: 1 }, { id: 2, status: 'done' }]);
    const v = await pick(h);
    expect(text()).toBe(`Semaine\n${line(' ', 1)}\n${line('x', 2)}`);
    expect(h.meetingActions).toHaveBeenCalledWith('m1');
    undo(v);
    expect(text()).toBe('Semaine\n');
  });

  it('says that a meeting has no action', async () => {
    await pick(host([]));
    expect(text()).toBe('Semaine\n');
    expect(said()).toContain('Cette réunion n’a aucune action.');
  });

  it('warns as a reference does that a confidential meeting makes the note confidential', async () => {
    const h = host([{ id: 1 }], { find: vi.fn(async () => [meeting({ confidential: true })]) });
    await pick(h);
    expect(h.picked).toHaveBeenCalledOnce();
  });

  it('says that there is no meeting to pick from', async () => {
    const v = make(host([], { find: vi.fn(async () => []) }));
    await type(v, '/actions');
    acceptCompletion(v);
    await wait();
    expect(text()).toBe('');
    expect(said()).toContain('Aucune réunion.');
  });
});

describe('« Mes actions ouvertes »', () => {
  it('inserts mine: overdue first, then by due date, then without one', async () => {
    const v = await mine(
      host([
        { id: 1, due: 'vendredi' },
        { id: 2, due: '2999-01-01' },
        { id: 3, due: '2000-01-01' },
        { id: 4, owner: 'Inès' },
        { id: 5, status: 'done' },
        { id: 6, owner: ' me ' },
      ]),
    );
    expect(text()).toBe([line(' ', 3), line(' ', 2), line(' ', 1), line(' ', 6)].join('\n'));
    undo(v);
    expect(text()).toBe('');
  });

  it('caps the list and says what it left out', async () => {
    await mine(host(Array.from({ length: 23 }, (_, i) => ({ id: i + 1 }))));
    expect(text().split('\n')).toHaveLength(20);
    expect(said()).toContain('3 autres actions ouvertes ne sont pas insérées.');
  });

  it('leaves the confidential ones out of a note that is not confidential, and says how many', async () => {
    await mine(host([{ id: 1, secret: true }, { id: 2 }]));
    expect(text()).toBe(line(' ', 2));
    expect(said()).toContain('1 action d’une réunion confidentielle n’est pas insérée');
  });

  it('takes them in a confidential note', async () => {
    await mine(host([{ id: 1, secret: true }], { confidential: () => true }));
    expect(text()).toBe(line(' ', 1));
    expect(said()).toBe('');
  });

  it('says when there is nothing to insert', async () => {
    await mine(host([{ id: 1, owner: 'Inès' }]));
    expect(text()).toBe('');
    expect(said()).toContain('Aucune action ouverte à votre nom.');
  });
});
