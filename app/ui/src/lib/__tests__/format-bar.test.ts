import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { completionStatus } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import NoteEditor from '../components/NoteEditor.svelte';
import FormatBar from '../components/FormatBar.svelte';

// The formatting bar above a note's body, and the note editor's own shortcuts.

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;
let view: EditorView | null = null;

// CodeMirror reports a focus change 10 ms after the DOM event.
const later = () => new Promise((r) => setTimeout(r, 20));

async function render(value: string) {
  components.push(
    mount(NoteEditor, {
      target,
      props: { value, label: 'Texte de la note', placeholder: '', onchange: () => {}, onblur: () => {}, onview: (v: EditorView | null) => (view = v) },
    }),
  );
  flushSync();
  expect(view).not.toBeNull();
  components.push(mount(FormatBar, { target, props: { view } }));
  flushSync();
  return view!;
}

const bar = () => target.querySelector<HTMLElement>('[role="toolbar"]')!;
const button = (name: string) => bar().querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!;
/** Presses a bar button as a mouse does: `mousedown` (which would take the focus), then `click`. */
function press(name: string): MouseEvent {
  const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
  button(name).dispatchEvent(down);
  button(name).click();
  flushSync();
  return down;
}
async function select(v: EditorView, anchor: number, head = anchor) {
  v.focus();
  v.dispatch({ selection: { anchor, head } });
  await later();
}
const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
function shortcut(v: EditorView, key: string): KeyboardEvent {
  const ev = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...mod });
  v.contentDOM.dispatchEvent(ev);
  return ev;
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});
afterEach(async () => {
  for (const c of components.reverse()) await unmount(c);
  components = [];
  view = null;
  target.remove();
});

describe('Format bar', () => {
  it('is a toolbar named « Mise en forme » with its buttons in order, each showing its shortcut', async () => {
    await render('');
    expect(bar().getAttribute('aria-label')).toBe('Mise en forme');
    const buttons = [...bar().querySelectorAll('button')];
    // The last one opens the « … » menu, which a narrow panel shows (its items are not in the bar until it opens).
    expect(buttons.map((b) => b.getAttribute('aria-label'))).toEqual([
      'Gras', 'Italique', 'Barré', 'Code', 'Lien', 'Liste à puces', 'Liste numérotée', 'Liste de cases', 'Citation', 'Tableau',
      'Autres options de mise en forme',
    ]);
    for (const b of buttons) expect(b.getAttribute('title')).toContain(b.getAttribute('aria-label')!);
    expect(button('Gras').title).toMatch(/(⌘|Ctrl\+)B/);
    expect(button('Italique').title).toMatch(/(⌘|Ctrl\+)I/);
    expect(button('Code').title).toMatch(/(⌘|Ctrl\+)E/);
    expect(button('Lien').title).toMatch(/(⌘|Ctrl\+)K/);
  });

  it('bold button wraps the selection and keeps focus in the editor', async () => {
    const v = await render('un mot clé');
    await select(v, 3, 6);
    const down = press('Gras');
    expect(down.defaultPrevented).toBe(true);
    expect(v.state.doc.toString()).toBe('un **mot** clé');
    expect(v.state.sliceDoc(v.state.selection.main.from, v.state.selection.main.to)).toBe('mot');
    await later();
    expect(v.hasFocus).toBe(true);
  });

  it('each button runs its command on the editor', async () => {
    const v = await render('texte');
    const cases: [string, string][] = [
      ['Italique', '*texte*'],
      ['Barré', '~~texte~~'],
      ['Code', '`texte`'],
      ['Lien', '[texte](https://)'],
      ['Liste à puces', '- texte'],
      ['Liste numérotée', '1. texte'],
      ['Liste de cases', '- [ ] texte'],
      ['Citation', '> texte'],
    ];
    for (const [name, want] of cases) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: 'texte' } });
      await select(v, 0, 5);
      press(name);
      expect(v.state.doc.toString(), name).toBe(want);
    }
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: '' } });
    await select(v, 0);
    press('Tableau');
    expect(v.state.doc.toString()).toBe('| Colonne | Colonne |\n| --- | --- |\n|  |  |');
  });

  it('does nothing without an editor', () => {
    components.push(mount(FormatBar, { target, props: { view: null } }));
    flushSync();
    expect(() => press('Gras')).not.toThrow();
  });
});

describe('Note editor shortcuts', () => {
  it('Mod-B, Mod-I, Mod-E and Mod-K reach the formatting commands', async () => {
    const v = await render('mot');
    const cases: [string, string][] = [
      ['b', '**mot**'],
      ['i', '*mot*'],
      ['e', '`mot`'],
      ['k', '[mot](https://)'],
    ];
    for (const [key, want] of cases) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: 'mot' } });
      await select(v, 0, 3);
      const ev = shortcut(v, key);
      expect(ev.defaultPrevented, key).toBe(true);
      expect(v.state.doc.toString(), key).toBe(want);
    }
  });

  it('the / menu is on', async () => {
    const v = await render('');
    await select(v, 0);
    v.dispatch({ changes: { from: 0, insert: '/' }, selection: { anchor: 1 }, userEvent: 'input.type' });
    await new Promise((r) => setTimeout(r, 250));
    expect(completionStatus(v.state)).toBe('active');
  });
});
