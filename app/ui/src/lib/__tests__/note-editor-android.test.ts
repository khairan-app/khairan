import { afterEach, expect, it, vi } from 'vitest';

// What CodeMirror looks at to choose how the text is written: the browser's name, and whether the page has an EditContext.
class FakeEditContext extends EventTarget {
  text: string;
  selectionStart: number;
  selectionEnd: number;
  constructor(o: { text: string; selectionStart: number; selectionEnd: number }) {
    super();
    [this.text, this.selectionStart, this.selectionEnd] = [o.text, o.selectionStart, o.selectionEnd];
  }
  updateText() {}
  updateSelection() {}
  updateSelectionBounds() {}
  updateCharacterBounds() {}
}
const given = (content: HTMLElement) => (content as HTMLElement & { editContext?: unknown }).editContext;

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.resetModules();
  document.body.innerHTML = '';
});

it('a note is written by the page itself on Android, never through an EditContext', async () => {
  vi.stubGlobal('EditContext', FakeEditContext);
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 17; Phone) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36');
  vi.resetModules();
  const { EditorView } = await import('@codemirror/view');
  const { createNoteEditor } = await import('../editor/noteEditor');

  // Left to itself, the library takes it there: otherwise this test would say nothing.
  const alone = new EditorView({ parent: document.body });
  expect(given(alone.contentDOM)).toBeInstanceOf(FakeEditContext);
  alone.destroy();

  const note = createNoteEditor(document.body, { doc: 'Accueil au 2e étage', label: 'Texte de la note', placeholder: '', onChange: () => {}, onBlur: () => {}, openLink: () => {} });
  expect(given(note.contentDOM)).toBeUndefined();
  expect(note.contentDOM.getAttribute('contenteditable')).toBe('true');
  note.destroy();
});
