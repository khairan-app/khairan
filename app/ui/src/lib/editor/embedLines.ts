// Lines holding one embedded reference on their own (`![title](steno:extract/<id>)`,
// `![name](steno:file/<id>)`), which `extractEmbeds.ts` and `attachments.ts` draw as block cards.
// They are kept up to date incrementally: a change reads again only the lines it touched, the
// other lines' blocks are moved with the change, and the fenced-code check looks the syntax tree up
// at each block instead of walking it. Typing in a 1 MiB note without any embed costs one line.
import type { Text, Transaction } from '@codemirror/state';
import type { SyntaxNode, Tree } from '@lezer/common';

/** A block of the document: a whole line, from its start to its end. */
export type LineBlock = { from: number; to: number };

/** Reads a line holding the needle: its block, or null when it is not one. */
export type ReadLine<T extends LineBlock> = (text: string, from: number, to: number) => T | null;

/** Reads the lines of `doc[from, to]` (whole lines) holding `needle`, in order, into `out`. */
function scanLines<T extends LineBlock>(doc: Text, from: number, to: number, needle: string, read: ReadLine<T>, out: T[]): void {
  const text = doc.sliceString(from, to);
  let idx = text.indexOf(needle);
  while (idx !== -1) {
    const line = doc.lineAt(from + idx);
    const block = read(line.text, line.from, line.to);
    if (block) out.push(block);
    const next = line.to + 1 - from;
    if (next >= text.length) break;
    idx = text.indexOf(needle, next);
  }
}

/** The blocks of the whole document (when the editor opens). */
export function scanLineBlocks<T extends LineBlock>(doc: Text, needle: string, read: ReadLine<T>): T[] {
  const out: T[] = [];
  scanLines(doc, 0, doc.length, needle, read, out);
  return out;
}

/**
 * The blocks after `tr`: those on lines the change did not touch are moved with it, the touched
 * lines are read again. Returns `prev` itself when nothing changed (no change, or no block before
 * nor after it).
 */
export function updateLineBlocks<T extends LineBlock>(prev: readonly T[], tr: Transaction, needle: string, read: ReadLine<T>): readonly T[] {
  if (!tr.docChanged) return prev;
  const doc = tr.state.doc;
  const changed: { fromA: number; toA: number; fromB: number; toB: number }[] = [];
  tr.changes.iterChangedRanges((fromA, toA, fromB, toB) => changed.push({ fromA, toA, fromB, toB }));

  const kept: T[] = [];
  let r = 0;
  for (const b of prev) {
    while (r < changed.length && changed[r].toA < b.from) r++;
    // Touched (edges included: typing at the end of the line changes it): read again below.
    if (r < changed.length && changed[r].fromA <= b.to) continue;
    const from = tr.changes.mapPos(b.from);
    kept.push({ ...b, from, to: from + (b.to - b.from) });
  }

  const fresh: T[] = [];
  let lastTo = -1;
  for (const c of changed) {
    const from = Math.max(doc.lineAt(c.fromB).from, lastTo + 1);
    const to = doc.lineAt(c.toB).to;
    if (from > to) continue;
    scanLines(doc, from, to, needle, read, fresh);
    lastTo = to;
  }
  if (fresh.length === 0 && kept.length === 0 && prev.length === 0) return prev;
  if (fresh.length === 0) return kept;

  const out: T[] = [];
  let i = 0;
  let j = 0;
  while (i < kept.length || j < fresh.length) {
    const next = j >= fresh.length || (i < kept.length && kept[i].from < fresh[j].from) ? kept[i++] : fresh[j++];
    if (out.length === 0 || out[out.length - 1].from !== next.from) out.push(next);
  }
  return out;
}

/** Whether `pos` is inside a fenced code block of `tree` (as parsed so far). */
export function inFencedCode(tree: Tree, pos: number): boolean {
  for (let n: SyntaxNode | null = tree.resolve(pos, 1); n; n = n.parent) if (n.name === 'FencedCode') return true;
  return false;
}
