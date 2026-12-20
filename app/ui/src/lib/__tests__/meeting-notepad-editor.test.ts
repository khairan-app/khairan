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

function setup(initial: Note[], mode: 'live' | 'meeting' = 'meeting') {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  const { doc, metas } = buildNotepadDoc(initial, initial.length > 0);
  const field = createNotepadLinesField(metas);
  const calls = {
    addNote: vi.fn(async (_m: string, text: string) => note(100, text)),
    updateNote: vi.fn(async () => null),
    deleteNote: vi.fn(async () => null),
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
