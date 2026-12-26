import { describe, expect, it, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import type { Note } from '../types';
import { createNoteEditor } from '../editor/noteEditor';
import { notepadMarkdown } from '../editor/noteMarkdown';
import { setBlock } from '../editor/format';
import {
  NotepadSync,
  buildNotepadDoc,
  createNotepadLinesField,
  hasCreatableText,
  isBeforeMeeting,
  notepadDecorations,
  notepadUndoExtension,
} from '../editor/meetingNotepad';

const ID = 'm-1100';
const note = (id: number, text: string, extra: Partial<Note> = {}): Note => ({
  id,
  meeting_id: ID,
  ts: '2026-11-24T10:05:00+01:00',
  text,
  source: 'user',
  at_s: 300,
  kind: 'text',
  private: false,
  ...extra,
});

function setup(
  initial: Note[],
  mode: 'live' | 'meeting' = 'meeting',
  onNotesMutated?: (notes: Note[]) => void,
  when: { planned?: boolean; startedAt?: string } = {},
) {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  const { doc, metas } = buildNotepadDoc(initial, initial.length > 0);
  const field = createNotepadLinesField(metas);
  const calls = {
    addNote: vi.fn(async (_m: string, text: string, _before?: number) => note(100, text)),
    updateNote: vi.fn(async (_id: number, _text: string) => null),
    deleteNote: vi.fn(async (_id: number) => null),
    restoreNote: vi.fn(async (_m: string, n: Pick<Note, 'text' | 'ts' | 'at_s' | 'kind' | 'private' | 'source'>) => ({
      id: 200,
      meeting_id: ID,
      ...n,
    })),
    openTranscript: vi.fn(),
    saveExtract: vi.fn(),
  };
  let sync: NotepadSync | null = null;
  const view = createNoteEditor(parent, {
    doc,
    label: 'Notes de la réunion',
    placeholder: '',
    language: notepadMarkdown,
    onChange: () => {},
    onUpdate: (u) => sync?.onUpdate(u),
    onBlur: () => sync?.flush(),
    openLink: () => {},
    extensions: [
      field,
      notepadUndoExtension(field),
      notepadDecorations({
        mode,
        planned: when.planned,
        startedAt: () => when.startedAt ?? null,
        field,
        placeholder: 'Ajouter une note…',
        isConfidential: () => false,
        onOpenTranscript: calls.openTranscript,
        onSaveExtract: calls.saveExtract,
      }),
    ],
  });
  sync = new NotepadSync(view, initial, {
    meetingId: () => ID,
    field,
    api: calls,
    onError: () => {},
    onNotesMutated,
    planned: () => when.planned ?? false,
    saveDelayMs: 50,
  });
  return {
    parent,
    view,
    field,
    sync,
    calls,
    cleanup: () => {
      sync?.destroy();
      view.destroy();
      parent.remove();
    },
  };
}

describe('notes written elsewhere', () => {
  it('go where their time puts them, whatever clock it is told in', () => {
    const here = [note(1, 'Budget', { ts: '2026-11-24T10:05:00+01:00' }), note(2, 'Calendrier', { ts: '2026-11-24T10:20:00+01:00' })];
    const ctx = setup(here);
    try {
      // On a phone at 10:10, and in a time zone an hour ahead at 10:30.
      const there = [note(3, 'Devis', { ts: '2026-11-24T09:10:00.500Z' }), note(4, 'Relances', { ts: '2026-11-24T11:30:00+02:00' })];
      ctx.sync?.syncRemote([...here, ...there]);
      expect(ctx.view.state.doc.toString().split('\n')).toEqual(['Budget', 'Devis', 'Calendrier', 'Relances', '']);
    } finally {
      ctx.cleanup();
    }
  });
});

describe('notes written before the meeting (#1173)', () => {
  const START = '2026-11-24T10:00:00+01:00';
  const prepared = (id: number, text: string, ts = '2026-11-23T18:30:00+01:00') => note(id, text, { ts, at_s: null });
  const gutter = (root: HTMLElement) => [...root.querySelectorAll('.cm-np-gutter')].map((e) => e.textContent);

  for (const mode of ['live', 'meeting'] as const) {
    it(`say « avant » instead of a time, and lead nowhere (${mode})`, () => {
      const ctx = setup([prepared(1, 'Demander le devis'), note(2, 'Devis vendredi')], mode, undefined, { startedAt: START });
      try {
        expect(gutter(ctx.parent)[0]).toBe('avant');
        expect(gutter(ctx.parent)[1]).toMatch(/^10:05/);
        const [first] = ctx.parent.querySelectorAll('.cm-np-gutter');
        expect(first.querySelector('button, time')).toBeNull();
        expect(first.querySelector<HTMLElement>('.cm-np-before')?.title).toBe('Écrite avant la réunion');
      } finally {
        ctx.cleanup();
      }
    });
  }

  it('is decided by the real start, whatever the offset; a note added afterwards keeps its time', () => {
    expect(isBeforeMeeting({ ts: '2026-11-24T08:59:59Z', at_s: null }, START)).toBe(true);
    expect(isBeforeMeeting({ ts: START, at_s: null }, START)).toBe(true);
    expect(isBeforeMeeting({ ts: START, at_s: 0 }, START)).toBe(false);
    expect(isBeforeMeeting({ ts: '2026-11-24T09:00:01Z', at_s: null }, START)).toBe(false);
    expect(isBeforeMeeting({ ts: null, at_s: null }, START)).toBe(false);
    expect(isBeforeMeeting({ ts: START, at_s: null }, null)).toBe(false);
  });

  it('a planned meeting shows no time, and a line typed between two others names the one below', async () => {
    const ctx = setup([prepared(1, '# Budget'), prepared(2, '# Équipe')], 'meeting', undefined, { planned: true, startedAt: START });
    try {
      expect(ctx.parent.querySelector('.cm-np-gutters')).toBeNull();
      const end = ctx.view.state.doc.line(1).to;
      ctx.view.dispatch({ changes: { from: end, insert: '\n- devis' } });
      await vi.waitFor(() => expect(ctx.calls.addNote).toHaveBeenCalledWith(ID, '- devis', 2));
      // At the end: no line below.
      ctx.calls.addNote.mockImplementationOnce(async (_m, text) => prepared(101, text));
      ctx.view.dispatch({ changes: { from: ctx.view.state.doc.length, insert: '- arrivée' } });
      await vi.waitFor(() => expect(ctx.calls.addNote).toHaveBeenLastCalledWith(ID, '- arrivée'));
    } finally {
      ctx.cleanup();
    }
  });

  it('once the meeting has started, a line’s place is its time', async () => {
    const ctx = setup([note(1, '# Budget'), note(2, '# Équipe')], 'live', undefined, { startedAt: START });
    try {
      ctx.view.dispatch({ changes: { from: ctx.view.state.doc.line(1).to, insert: '\n- devis' } });
      await vi.waitFor(() => expect(ctx.calls.addNote).toHaveBeenCalledWith(ID, '- devis'));
    } finally {
      ctx.cleanup();
    }
  });
});

describe('meeting notepad editor (#1100)', () => {
  it('treats --- under a line as a horizontal rule, never a setext heading', () => {
    const state = EditorState.create({ doc: 'Première note\n---', extensions: [notepadMarkdown] });
    const names: string[] = [];
    syntaxTree(state).iterate({ enter: (n) => void names.push(n.name) });
    expect(names).toContain('HorizontalRule');
    expect(names.some((n) => n.startsWith('SetextHeading'))).toBe(false);
  });

  it('waits for real content before creating a note on a bare list prefix', () => {
    expect(hasCreatableText('')).toBe(false);
    expect(hasCreatableText('   ')).toBe(false);
    expect(hasCreatableText('- ')).toBe(false);
    expect(hasCreatableText('1. ')).toBe(false);
    expect(hasCreatableText('- [ ] ')).toBe(false);
    expect(hasCreatableText('## ')).toBe(false);
    expect(hasCreatableText('- point')).toBe(true);
    expect(hasCreatableText('A')).toBe(true);
  });

  it('keeps each line’s identity across Enter at col 0 and multi-line setBlock', () => {
    const ctx = setup([note(1, 'Première'), note(2, 'Deuxième')]);
    try {
      // Enter at start of line 1 pushes note 1 down to line 2; line 1 is a fresh blank slot.
      ctx.view.dispatch({ changes: { from: 0, to: 0, insert: '\n' } });
      const metas = ctx.view.state.field(ctx.field);
      expect(metas[0].id).toBeNull();
      expect(metas[1].id).toBe(1);
      expect(metas[2].id).toBe(2);

      // Multi-line setBlock('bullet') on lines 2..3 preserves both ids.
      const l2 = ctx.view.state.doc.line(2);
      const l3 = ctx.view.state.doc.line(3);
      ctx.view.dispatch({ selection: { anchor: l2.from, head: l3.to } });
      setBlock('bullet')(ctx.view);
      const after = ctx.view.state.field(ctx.field);
      expect(after[1].id).toBe(1);
      expect(after[2].id).toBe(2);
      expect(ctx.view.state.doc.line(2).text).toBe('- Première');
      expect(ctx.view.state.doc.line(3).text).toBe('- Deuxième');
    } finally {
      ctx.cleanup();
    }
  });

  it('renders clickable timestamps and the extract button on marked moments in meeting mode', () => {
    const ctx = setup([
      note(1, 'Point budget'),
      note(2, '', { kind: 'mark', at_s: 125 }),
      note(3, 'Aparté', { private: true }),
    ]);
    try {
      const tsBtns = ctx.parent.querySelectorAll<HTMLButtonElement>('.cm-np-ts-btn');
      expect(tsBtns).toHaveLength(3);
      tsBtns[0].click();
      expect(ctx.calls.openTranscript).toHaveBeenCalledWith('2026-11-24T10:05:00+01:00', tsBtns[0]);

      const extractBtn = ctx.parent.querySelector<HTMLButtonElement>('button[data-extract]');
      expect(extractBtn).not.toBeNull();
      extractBtn!.click();
      expect(ctx.calls.saveExtract).toHaveBeenCalledWith(2);

      // Empty marked moment shows its label placeholder.
      const ph = ctx.parent.querySelector<HTMLElement>('.cm-np-mark-ph');
      expect(ph?.dataset.placeholder).toBe('Moment marqué — ajouter un libellé');
    } finally {
      ctx.cleanup();
    }
  });

  it('shows only the marked-moment placeholder (not the empty-editor one) when a mark is the sole line', () => {
    const ctx = setup([], 'live');
    try {
      ctx.sync.insertMark(note(9, '', { kind: 'mark', at_s: 42 }));
      const phs = [...ctx.parent.querySelectorAll<HTMLElement>('.cm-np-mark-ph')];
      expect(phs).toHaveLength(1);
      expect(phs[0].dataset.placeholder).toBe('Moment marqué — ajouter un libellé');
    } finally {
      ctx.cleanup();
    }
  });

  it('restores a deleted marked moment on Undo with its original kind, at_s and source', async () => {
    const ctx = setup([
      note(1, 'Début'),
      note(2, 'Point clé', { kind: 'mark', at_s: 185, source: 'voice', ts: '2026-11-24T10:08:05+01:00' }),
    ]);
    try {
      const l2 = ctx.view.state.doc.line(2);
      ctx.view.dispatch({ changes: { from: l2.from - 1, to: l2.to, insert: '' } });
      // Deletes go to the core in order, after the writes queued before them.
      await new Promise((r) => setTimeout(r, 0));
      expect(ctx.calls.deleteNote).toHaveBeenCalledWith(2);

      undo(ctx.view);
      await new Promise((r) => setTimeout(r, 0));
      expect(ctx.calls.restoreNote).toHaveBeenCalledWith(ID, {
        text: 'Point clé',
        ts: '2026-11-24T10:08:05+01:00',
        at_s: 185,
        kind: 'mark',
        private: false,
        source: 'voice',
      });
    } finally {
      ctx.cleanup();
    }
  });
});

/** Lets queued writes, binds and debounced saves (50 ms here) run. */
async function drain(ms = 120) {
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
  await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
}

const deferred = <T>() => {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
};

describe('meeting notepad: saving (#1199 review)', () => {
  it('still saves text typed while a save was in flight, even when its own snapshot comes back as data', async () => {
    const ctx = setup([note(1, 'Relancer Malo')]);
    try {
      const first = deferred<null>();
      ctx.calls.updateNote.mockImplementationOnce(() => first.promise);
      const l1 = ctx.view.state.doc.line(1);
      ctx.view.dispatch({ changes: { from: l1.to, insert: ' abc' } });
      await drain();
      expect(ctx.calls.updateNote).toHaveBeenCalledWith(1, 'Relancer Malo abc');

      // Typed while « abc » is being saved, then the save answers.
      ctx.view.dispatch({ changes: { from: ctx.view.state.doc.line(1).to, insert: 'd' } });
      first.resolve(null);
      await new Promise((r) => setTimeout(r, 0));
      // What the page had (the editor's own lines) must not count as saved.
      ctx.sync.syncRemote([note(1, 'Relancer Malo abcd')]);
      await drain();
      expect(ctx.calls.updateNote).toHaveBeenLastCalledWith(1, 'Relancer Malo abcd');
    } finally {
      ctx.cleanup();
    }
  });

  it('creates and deletes many lines one at a time, in order, with a single snapshot for the page', async () => {
    const snapshots: Note[][] = [];
    const ctx = setup([], 'meeting', (n) => void snapshots.push(n));
    try {
      let inFlight = 0;
      let most = 0;
      let id = 1000;
      ctx.calls.addNote.mockImplementation(async (_m: string, text: string) => {
        most = Math.max(most, ++inFlight);
        await new Promise((r) => setTimeout(r, 0));
        inFlight--;
        return note(id++, text);
      });
      const lines = Array.from({ length: 200 }, (_, i) => `Point ${i + 1}`);
      ctx.view.dispatch({ changes: { from: 0, insert: lines.join('\n') } });
      await vi.waitFor(() => expect(ctx.calls.addNote).toHaveBeenCalledTimes(200), { timeout: 5000 });
      await drain();
      expect(ctx.calls.addNote.mock.calls.map((c) => c[1])).toEqual(lines);
      expect(most).toBe(1);
      expect(ctx.view.state.field(ctx.field).every((m) => m.id !== null)).toBe(true);
      expect(snapshots).toHaveLength(1);
      expect(snapshots[0]).toHaveLength(200);

      ctx.view.dispatch({ changes: { from: 0, to: ctx.view.state.doc.length, insert: '' } });
      await vi.waitFor(() => expect(ctx.calls.deleteNote).toHaveBeenCalledTimes(200), { timeout: 5000 });
      await drain();
      // The first line is kept, emptied, and removed after the save delay: one more snapshot.
      expect(snapshots.length).toBeLessThanOrEqual(3);
      expect(snapshots.at(-1)).toEqual([]);
    } finally {
      ctx.cleanup();
    }
  });
});

describe('meeting notepad: asides stay private (#1199 review)', () => {
  const ASIDE_TS = '2026-11-24T10:12:00+01:00';

  it('keeps both halves private when Enter splits an aside line', async () => {
    const ctx = setup([note(1, 'Salaire de Paul : 50k', { private: true, ts: ASIDE_TS, at_s: 720 })]);
    try {
      ctx.view.dispatch({ changes: { from: 'Salaire de Paul :'.length, insert: '\n' } });
      const metas = ctx.view.state.field(ctx.field);
      expect(metas[0].private && metas[1].private).toBe(true);
      await drain();
      expect(ctx.calls.addNote).not.toHaveBeenCalled();
      expect(ctx.calls.restoreNote).toHaveBeenCalledWith(ID, {
        text: ' 50k',
        ts: ASIDE_TS,
        at_s: 720,
        kind: 'text',
        private: true,
        source: 'user',
      });
      expect(ctx.calls.updateNote).toHaveBeenCalledWith(1, 'Salaire de Paul :');
      expect(ctx.view.state.field(ctx.field)[1]).toMatchObject({ id: 200, private: true });
    } finally {
      ctx.cleanup();
    }
  });

  it('makes the joined line private when Backspace joins an aside line to a public one', async () => {
    const ctx = setup([note(1, 'Budget validé. '), note(2, 'Salaire de Paul : 50k', { private: true, ts: ASIDE_TS })]);
    try {
      const l2 = ctx.view.state.doc.line(2);
      ctx.view.dispatch({ changes: { from: l2.from - 1, to: l2.from, insert: '' } });
      expect(ctx.view.state.field(ctx.field)[0].private).toBe(true);
      await drain();
      // The public note never receives the aside's text: it is replaced by a private copy.
      expect(ctx.calls.updateNote).not.toHaveBeenCalled();
      expect(ctx.calls.addNote).not.toHaveBeenCalled();
      expect(ctx.calls.deleteNote.mock.calls.map((c) => c[0]).sort()).toEqual([1, 2]);
      expect(ctx.calls.restoreNote).toHaveBeenCalledWith(ID, {
        text: 'Budget validé. Salaire de Paul : 50k',
        ts: '2026-11-24T10:05:00+01:00',
        at_s: 300,
        kind: 'text',
        private: true,
        source: 'user',
      });
      expect(ctx.view.state.field(ctx.field)[0]).toMatchObject({ id: 200, private: true });
    } finally {
      ctx.cleanup();
    }
  });

  it('replaces a line being created public by a private one when an aside line joins it', async () => {
    const ctx = setup([note(2, 'Salaire de Paul : 50k', { private: true, ts: ASIDE_TS })]);
    try {
      const created = deferred<Note>();
      ctx.calls.addNote.mockImplementationOnce(() => created.promise);
      ctx.view.dispatch({ changes: { from: 0, insert: 'Budget validé. \n' } });
      await new Promise((r) => setTimeout(r, 0));
      expect(ctx.calls.addNote).toHaveBeenCalledWith(ID, 'Budget validé. ');
      expect(ctx.view.state.field(ctx.field)[0].private).toBe(false);

      // Backspace at the start of the aside line while « Budget validé. » is being created.
      const l2 = ctx.view.state.doc.line(2);
      ctx.view.dispatch({ changes: { from: l2.from - 1, to: l2.from, insert: '' } });
      created.resolve(note(100, 'Budget validé. '));
      await drain();
      expect(ctx.calls.deleteNote.mock.calls.map((c) => c[0]).sort()).toEqual([100, 2]);
      expect(ctx.calls.updateNote).not.toHaveBeenCalled();
      expect(ctx.calls.restoreNote).toHaveBeenCalledWith(ID, expect.objectContaining({ text: 'Budget validé. Salaire de Paul : 50k', private: true }));
      expect(ctx.view.state.field(ctx.field)[0]).toMatchObject({ id: 200, private: true });
    } finally {
      ctx.cleanup();
    }
  });

  it('leaves a new line typed after an aside line (Enter at its end) to the usual rule', async () => {
    const ctx = setup([note(1, 'Salaire de Paul : 50k', { private: true })]);
    try {
      const end = ctx.view.state.doc.line(1).to;
      ctx.view.dispatch({ changes: { from: end, insert: '\nProchain point' } });
      expect(ctx.view.state.field(ctx.field)[1].private).toBe(false);
      await drain();
      expect(ctx.calls.addNote).toHaveBeenCalledWith(ID, 'Prochain point');
      expect(ctx.calls.restoreNote).not.toHaveBeenCalled();
      expect(ctx.calls.updateNote).not.toHaveBeenCalled();
    } finally {
      ctx.cleanup();
    }
  });
});
