import { EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { caretTouched } from '../caret';

/** What the browser itself says of the caret comes after the timers: not at all here, where only they run. */
const late = (e: Event) => e.isTrusted && e.stopImmediatePropagation();

beforeEach(() => {
  vi.useFakeTimers();
  window.addEventListener('selectionchange', late, true);
});
afterEach(() => {
  window.removeEventListener('selectionchange', late, true);
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** A note is touched before « demander »: it has the focus, then the system puts the caret there, `after` milliseconds later. Where the editor
 *  has its own once the timers have run, and whether the one of the finger is still on the page. */
function touched(extensions: Extension, after: number) {
  const view = new EditorView({ parent: document.body, state: EditorState.create({ doc: 'Accueil au 2e étage.\nBadge à demander la veille.', extensions }) });
  const line = view.contentDOM.querySelectorAll('.cm-line')[1].firstChild;
  view.contentDOM.focus();
  document.getSelection()?.removeAllRanges();
  vi.advanceTimersByTime(after);
  document.getSelection()?.collapse(line, 8);
  vi.advanceTimersByTime(50);
  const caret = view.state.selection.main.head;
  const shown = document.getSelection();
  const kept = shown?.anchorNode === line && shown?.anchorOffset === 8;
  view.destroy();
  return { caret, kept };
}

it.each([0, 8])('the caret stays where a note was touched, however long the page took to answer the touch: %i ms', (after) => {
  // Left to itself, the editor puts its own caret back: otherwise this test would say nothing.
  expect(touched([], after)).toEqual({ caret: 0, kept: false });
  expect(touched(caretTouched, after)).toEqual({ caret: 'Accueil au 2e étage.\nBadge à '.length, kept: true });
});
