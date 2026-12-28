// Where a note is written, when a finger chose it.

import { EditorView } from '@codemirror/view';

/**
 * A touch that opens the keyboard also puts the caret where the finger was, and the browser says so (`selectionchange`) once the timers that are
 * due have run. CodeMirror sets one at the focus, for 10 ms later, which writes the editor's own caret again: the start of a note just opened. An
 * iPhone's page often takes longer than that to answer the touch, and the note was then written from its start, wherever it was touched. The
 * editor is told just before that timer. It reads the page to know the caret, so being told twice changes nothing.
 */
export const caretTouched = EditorView.domEventObservers({
  focus: () => void setTimeout(() => document.dispatchEvent(new Event('selectionchange')), 9),
});
