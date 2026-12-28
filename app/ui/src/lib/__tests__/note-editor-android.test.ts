import type { EditorView } from '@codemirror/view';
import { afterEach, expect, it, vi } from 'vitest';
import type { ReferenceHost } from '../editor/references';
import type { LinkTarget } from '../types';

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
const ANDROID = 'Mozilla/5.0 (Linux; Android 17; Phone) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36';
const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)';
/** The editor as it is loaded there. */
const on = (agent: string) => {
  vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue(agent);
  vi.resetModules();
};

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.resetModules();
  document.body.innerHTML = '';
});

it('a note is written by the page itself on Android, never through an EditContext', async () => {
  vi.stubGlobal('EditContext', FakeEditContext);
  on(ANDROID);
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

it('the menus of a note follow what is typed on Android, whose keyboards write every word as a composition; on a computer, one is not disturbed', async () => {
  for (const [agent, open] of [
    [ANDROID, true],
    [MAC, false],
  ] as const) {
    on(agent);
    const { EditorState } = await import('@codemirror/state');
    const { CompletionContext } = await import('@codemirror/autocomplete');
    const { slashSource } = await import('../editor/slashMenu');
    const { referenceSource } = await import('../editor/referenceMenu');
    const at = (text: string, composing: boolean) =>
      new CompletionContext(EditorState.create({ doc: text }), text.length, false, { composing } as EditorView);
    const found: LinkTarget = { kind: 'note', target: '3', title: 'Visite des locaux', date: null, meeting: null, project_id: null, project: null, confidential: false };
    const references = referenceSource({ find: async () => [found] } as Partial<ReferenceHost> as ReferenceHost);
    expect(slashSource(at('/ti', false))).not.toBeNull();
    expect(slashSource(at('/ti', true)) !== null).toBe(open);
    expect(await references(at('[[vis', false))).not.toBeNull();
    expect((await references(at('[[vis', true))) !== null).toBe(open);
  }
});
