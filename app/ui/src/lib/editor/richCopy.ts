// Copying or cutting a selection of a note also puts it on the clipboard formatted (#1175). The
// plain text stays the Markdown the editor writes: it is what a paste into a note, a code editor or
// a terminal reads, this editor included.
import { syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { ViewPlugin } from '@codemirror/view';
import { selectionHtml } from '../noteExport';
import { scanLine } from '../references';
import { attachmentsField } from './attachments';
import { CODE } from './syntax';

/** Past this many characters a selection is copied as plain text only: converting it would freeze the window. */
export const RICH_COPY_MAX = 100_000;

/** Whether `[from, to]` lies inside the code of one code span or block, its marks left out. */
function inCode(state: EditorState, from: number, to: number): boolean {
  for (let n: ReturnType<ReturnType<typeof syntaxTree>['resolveInner']> | null = syntaxTree(state).resolveInner(from, 1); n; n = n.parent) {
    if (!CODE.has(n.name)) continue;
    if (n.name !== 'FencedCode') return n.from <= from && to <= n.to && !(from === n.from && to === n.to);
    const open = state.doc.lineAt(n.from);
    const close = state.doc.lineAt(n.to);
    const closed = close.number > open.number && /^[ \t>]*(`{3,}|~{3,})[ \t]*$/.test(close.text);
    return from > open.to && to <= (closed ? close.from - 1 : n.to);
  }
  return false;
}

/** The selected Markdown, each range widened to whole references: an address cut off its label would show. */
function selected(state: EditorState): { text: string; code: boolean } | null {
  const ranges = state.selection.ranges.filter((r) => !r.empty);
  if (!ranges.length || ranges.reduce((n, r) => n + r.to - r.from, 0) > RICH_COPY_MAX) return null;
  if (ranges.length === 1 && inCode(state, ranges[0].from, ranges[0].to))
    return { text: state.sliceDoc(ranges[0].from, ranges[0].to), code: true };
  const widened = (pos: number, end: 'from' | 'to') => {
    const line = state.doc.lineAt(pos);
    const cut = scanLine(line.text, line.from).find((r) => r.from < pos && pos < r.to);
    return cut ? cut[end] : pos;
  };
  return { text: ranges.map((r) => state.sliceDoc(widened(r.from, 'from'), widened(r.to, 'to'))).join('\n'), code: false };
}

const escapeCode = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export const richCopy = ViewPlugin.define((view) => {
  let pending: ReturnType<typeof selected> = null;
  // Read before the editor's own handler, which deletes what is cut.
  const before = () => (pending = selected(view.state));
  // After it: the plain text is there, and this adds to it.
  const after = (e: ClipboardEvent) => {
    if (!e.defaultPrevented || !e.clipboardData || !pending) return;
    const html = pending.code
      ? `<pre><code>${escapeCode(pending.text)}</code></pre>`
      : selectionHtml(pending.text, [...view.state.field(attachmentsField, false)?.values() ?? []]);
    e.clipboardData.setData('text/html', html);
  };
  const events = ['copy', 'cut'] as const;
  for (const type of events) {
    view.dom.addEventListener(type, before, true);
    view.dom.addEventListener(type, after);
  }
  return {
    destroy() {
      for (const type of events) {
        view.dom.removeEventListener(type, before, true);
        view.dom.removeEventListener(type, after);
      }
    },
  };
});
