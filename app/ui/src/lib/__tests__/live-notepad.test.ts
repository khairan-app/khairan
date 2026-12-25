import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import type { Note } from '../types';
import { notesMarkdown } from '../report';
import { toasts } from '../ui.svelte';
import LiveNotepad from '../components/LiveNotepad.svelte';

// The notepad of the Live screen (#944, #1100): live-preview markdown editor, one line per
// timestamped note, saved while typing, "mark this moment", Undo via restore_note.

const mocks = vi.hoisted(() => ({
  addNote: vi.fn(),
  updateNote: vi.fn(),
  deleteNote: vi.fn(),
  restoreNote: vi.fn(),
  markMoment: vi.fn(),
  getMeeting: vi.fn(),
  resolveLinks: vi.fn(),
  findLinkTargets: vi.fn(),
  handlers: {} as Record<string, ((p: unknown) => void)[]>,
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: vi.fn(),
  api: new Proxy({}, { get: (_, k: string) => (k in mocks && k !== 'handlers' ? mocks[k as 'addNote'] : async () => null) }),
  onEvent: (name: string, fn: (p: unknown) => void) => {
    (mocks.handlers[name] ??= []).push(fn);
    return () => {
      mocks.handlers[name] = mocks.handlers[name].filter((f) => f !== fn);
    };
  },
}));

const ID = 'm-944';
let stored: Note[] = [];
let next = 10;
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

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

function editorView(): EditorView {
  const el = target.querySelector<HTMLElement>('.cm-editor');
  if (!el) throw new Error('no .cm-editor');
  const v = EditorView.findFromDOM(el);
  if (!v) throw new Error('no EditorView');
  return v;
}

const docLines = () => editorView().state.doc.toString().split('\n');

beforeEach(async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers = {};
  next = 10;
  stored = [note(1, '# Budget'), note(2, '- revoir le devis'), note(3, 'Jade part en janvier', { private: true })];
  mocks.addNote.mockReset().mockImplementation(async (_: string, text: string) => {
    const n = note(next++, text);
    stored.push(n);
    return { ...n };
  });
  mocks.updateNote.mockReset().mockImplementation(async (id: number, text: string) => {
    const n = stored.find((x) => x.id === id);
    if (n) n.text = text;
    return null;
  });
  mocks.deleteNote.mockReset().mockImplementation(async (id: number) => {
    stored = stored.filter((x) => x.id !== id);
    return null;
  });
  mocks.restoreNote.mockReset().mockImplementation(async (_: string, n: Pick<Note, 'text' | 'ts' | 'at_s' | 'kind' | 'private' | 'source'>) => {
    const created: Note = { id: next++, meeting_id: ID, ...n };
    stored.push(created);
    return { ...created };
  });
  mocks.markMoment.mockReset().mockImplementation(async () => {
    const n = note(next++, '', { kind: 'mark', at_s: 420 });
    stored.push(n);
    return { ...n };
  });
  mocks.resolveLinks.mockReset().mockResolvedValue([]);
  mocks.findLinkTargets.mockReset().mockResolvedValue([]);
  mocks.getMeeting.mockReset().mockImplementation(async () => ({ notes: stored.map((n) => ({ ...n })) }));
  component = mount(LiveNotepad, { target, props: { meetingId: ID, loaded: stored.map((n) => ({ ...n })) } });
  await settle();
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
  vi.useRealTimers();
});

describe('live notepad', () => {
  it('shows the notes in one live-preview editor with formatting bar and marks the aside line', () => {
    expect(docLines()).toEqual(['# Budget', '- revoir le devis', 'Jade part en janvier', '']);
    expect(target.querySelector('[role="toolbar"][aria-label="Mise en forme"]')).not.toBeNull();
    const cmLines = [...target.querySelectorAll('.cm-line')];
    expect(cmLines[0].classList.contains('cm-h1')).toBe(true);
    expect(cmLines[2].classList.contains('cm-np-private')).toBe(true);
    expect(target.querySelectorAll('.cm-np-flag[title*="aparté"]')).toHaveLength(1);
  });

  it('saves a new line from its first character, updates while typing, and Enter starts a new line', async () => {
    const v = editorView();
    const end = v.state.doc.length;
    v.dispatch({ changes: { from: end, insert: 'A' }, selection: { anchor: end + 1 } });
    await settle();
    expect(mocks.addNote).toHaveBeenCalledWith(ID, 'A');

    v.dispatch({ changes: { from: end + 1, insert: 'ppeler Malo' }, selection: { anchor: end + 12 } });
    await vi.advanceTimersByTimeAsync(450);
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledWith(10, 'Appeler Malo');
    expect(stored.find((n) => n.id === 10)?.text).toBe('Appeler Malo');

    const lineEnd = v.state.doc.length;
    v.dispatch({ changes: { from: lineEnd, insert: '\n' }, selection: { anchor: lineEnd + 1 } });
    await settle();
    expect(docLines().at(-1)).toBe('');
    expect(mocks.addNote).toHaveBeenCalledTimes(1);
  });

  it('removes a newly created line when emptied', async () => {
    const v = editorView();
    const end = v.state.doc.length;
    v.dispatch({ changes: { from: end, insert: 'x' }, selection: { anchor: end + 1 } });
    await settle();
    expect(mocks.addNote).toHaveBeenCalledWith(ID, 'x');

    v.dispatch({ changes: { from: end, to: end + 1, insert: '' }, selection: { anchor: end } });
    await vi.advanceTimersByTimeAsync(450);
    await settle();
    expect(mocks.deleteNote).toHaveBeenCalledWith(10);
  });

  it('edits a line, deletes it when removed, and Undo restores it with its original metadata', async () => {
    const v = editorView();
    const line2 = v.state.doc.line(2);
    v.dispatch({ changes: { from: line2.from, to: line2.to, insert: '- revoir le devis avec Malo' } });
    await vi.advanceTimersByTimeAsync(450);
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledWith(2, '- revoir le devis avec Malo');

    // Remove line 2 (and its line break).
    const l2 = v.state.doc.line(2);
    v.dispatch({ changes: { from: l2.from - 1, to: l2.to, insert: '' } });
    await settle();
    expect(mocks.deleteNote).toHaveBeenCalledWith(2);
    expect(docLines()).toEqual(['# Budget', 'Jade part en janvier', '']);

    // Undo puts line 2 back through restoreNote with its original ts and at_s.
    undo(v);
    await settle();
    expect(mocks.restoreNote).toHaveBeenCalledWith(
      ID,
      expect.objectContaining({
        text: '- revoir le devis avec Malo',
        ts: '2026-11-24T10:05:00+01:00',
        at_s: 300,
        kind: 'text',
        private: false,
      }),
    );
  });

  it('marks the moment with the button or the keyboard shortcut', async () => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'M', metaKey: true, shiftKey: true, bubbles: true, cancelable: true }));
    await settle();
    expect(mocks.markMoment).toHaveBeenCalledWith(ID);
    expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(1);
    target.querySelector<HTMLButtonElement>('.markbtn')!.click();
    await settle();
    expect(mocks.markMoment).toHaveBeenCalledTimes(2);
    expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(2);
  });

  describe('the cursor after a mark (#1313)', () => {
    const button = () => target.querySelector<HTMLButtonElement>('.markbtn')!;
    const shortcut = async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'M', metaKey: true, shiftKey: true, bubbles: true, cancelable: true }));
      await settle();
    };
    // What a click, or Enter and Space on the focused button, do in Chromium.
    const press = async () => {
      button().focus();
      button().click();
      await settle();
    };
    const cursorLine = () => {
      const v = editorView();
      return v.state.doc.lineAt(v.state.selection.main.head).number;
    };
    const type = (text: string) => {
      const v = editorView();
      v.dispatch(v.state.replaceSelection(text));
    };
    const enter = () => editorView().contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const placeCursor = (anchor: number) => {
      const v = editorView();
      v.focus();
      v.dispatch({ selection: { anchor } });
    };
    const elsewhere: HTMLElement[] = [];
    afterEach(() => {
      for (const el of elsewhere.splice(0)) el.remove();
    });

    it('goes to the new mark after the button, so the label typed then Enter give one labelled mark', async () => {
      await press();
      expect(editorView().hasFocus).toBe(true);
      expect(cursorLine()).toBe(4);
      type('Demander le budget');
      enter();
      await vi.advanceTimersByTimeAsync(450);
      await settle();
      expect(mocks.markMoment).toHaveBeenCalledTimes(1);
      expect(mocks.updateNote).toHaveBeenCalledWith(10, 'Demander le budget');
      expect(docLines().slice(3)).toEqual(['Demander le budget', '', '']);
      expect(cursorLine()).toBe(5);
    });

    it('goes to the first line of an empty pad', async () => {
      await unmount(component!);
      target.replaceChildren();
      stored = [];
      component = mount(LiveNotepad, { target, props: { meetingId: ID, loaded: [] } });
      await settle();
      await press();
      expect(editorView().hasFocus).toBe(true);
      type('Demander le budget');
      expect(docLines()).toEqual(['Demander le budget']);
    });

    it('goes to the mark from the middle of a typed line, which keeps its text and place', async () => {
      placeCursor(3);
      await shortcut();
      expect(editorView().hasFocus).toBe(true);
      expect(cursorLine()).toBe(4);
      expect(docLines()).toEqual(['# Budget', '- revoir le devis', 'Jade part en janvier', '', '']);
    });

    it('goes to the mark already read back before the core answered', async () => {
      let answer = () => {};
      mocks.markMoment.mockImplementation(() => {
        const n = note(next++, '', { kind: 'mark', at_s: 420 });
        stored.push(n);
        return new Promise<Note>((resolve) => (answer = () => resolve({ ...n })));
      });
      await press();
      for (const fn of mocks.handlers['steno://notes'] ?? []) fn({ meeting_id: ID });
      await vi.advanceTimersByTimeAsync(200);
      await settle();
      expect(editorView().hasFocus).toBe(false);
      answer();
      await settle();
      expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(1);
      expect(editorView().hasFocus).toBe(true);
      const line = editorView().state.doc.line(cursorLine());
      expect(line.length).toBe(0);
      type('Budget');
      await vi.advanceTimersByTimeAsync(450);
      await settle();
      expect(mocks.updateNote).toHaveBeenCalledWith(10, 'Budget');
    });

    it.each([
      ['another field', '<input>'],
      ['a dialog', '<dialog open><button>OK</button></dialog>'],
    ])('adds the mark without moving the focus from %s', async (_, html) => {
      const host = document.createElement('div');
      host.innerHTML = html;
      document.body.appendChild(host);
      elsewhere.push(host);
      const field = host.querySelector<HTMLElement>('input, button')!;
      field.focus();
      await shortcut();
      expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(1);
      expect(document.activeElement).toBe(field);
    });

    it('leaves the focus where it is when the mark fails', async () => {
      mocks.markMoment.mockRejectedValue('Aucune écoute en cours');
      await press();
      expect(document.activeElement).toBe(button());
      expect(toasts.list.map((x) => x.text)).toContain('Aucune écoute en cours');
      expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(0);
    });

    it('leaves the focus where it is for a mark made outside the notepad (⌃⌥M, the island)', async () => {
      button().focus();
      stored.push(note(60, '', { kind: 'mark', at_s: 480 }));
      for (const fn of mocks.handlers['steno://notes'] ?? []) fn({ meeting_id: ID });
      await vi.advanceTimersByTimeAsync(200);
      await settle();
      expect(target.querySelectorAll('.cm-line.cm-np-mark')).toHaveLength(1);
      expect(document.activeElement).toBe(button());
    });
  });

  it('merges a note added elsewhere without disturbing the editor', async () => {
    stored.push(note(50, 'Dictée : prévenir le support', { source: 'voice', ts: '2026-11-24T10:06:00+01:00' }));
    for (const fn of mocks.handlers['steno://notes'] ?? []) fn({ meeting_id: ID });
    await vi.advanceTimersByTimeAsync(200);
    await settle();
    expect(docLines()).toContain('Dictée : prévenir le support');
    for (const fn of mocks.handlers['steno://notes'] ?? []) fn({ meeting_id: 'another' });
    await vi.advanceTimersByTimeAsync(200);
    await settle();
    // Once when shown, once for its meeting's event.
    expect(mocks.getMeeting).toHaveBeenCalledTimes(2);
  });
});

describe('notes in the printed summary', () => {
  it('keeps the outline, the times and the marked moments, never the notes of an aside', () => {
    const md = notesMarkdown(
      [
        note(1, '# Budget', { at_s: 60 }),
        note(2, '- revoir le devis', { at_s: 65 }),
        note(3, 'Relancer le prestataire', { at_s: null }),
        note(4, '', { kind: 'mark', at_s: 3725 }),
        note(5, 'Jade part en janvier', { private: true }),
      ],
      'Notes prises pendant la réunion',
      'Moment marqué',
    );
    expect(md).toBe(
      '\n\n## Notes prises pendant la réunion\n\n### Budget (01:00)\n- revoir le devis (01:05)\n- Relancer le prestataire\n- ⏱ (1:02:05) Moment marqué\n',
    );
    expect(notesMarkdown([note(5, 'x', { private: true })], 'Notes', 'Moment')).toBe('');
  });
});
