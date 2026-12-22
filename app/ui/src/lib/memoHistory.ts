// What the history panel of a note shows of the differences between two texts (#1168).
import type { EditHunk } from './assistDiff';

export type DiffBlock =
  | { kind: 'equal' | 'del' | 'add'; text: string }
  /** Unchanged lines left out. */
  | { kind: 'fold'; lines: number }
  /** Changed lines past the limit, left out. */
  | { kind: 'cut'; lines: number };

/** Unchanged lines shown on each side of a change. */
const CONTEXT = 2;
/** Lines of one removed or added passage shown at most: a whole large note is not laid out twice. */
export const MAX_BLOCK_LINES = 400;

/** `hunks` as shown: the changes with a little context, long unchanged or changed passages cut. */
export function foldHunks(hunks: readonly EditHunk[]): DiffBlock[] {
  const out: DiffBlock[] = [];
  const equal = (lines: string[]) => {
    if (lines.length) out.push({ kind: 'equal', text: lines.join('\n') });
  };
  const changed = (kind: 'del' | 'add', lines: string[]) => {
    if (!lines.length) return;
    const sign = kind === 'del' ? '- ' : '+ ';
    out.push({ kind, text: lines.slice(0, MAX_BLOCK_LINES).map((l) => sign + l).join('\n') });
    if (lines.length > MAX_BLOCK_LINES) out.push({ kind: 'cut', lines: lines.length - MAX_BLOCK_LINES });
  };
  hunks.forEach((h, i) => {
    if (h.kind === 'change') {
      changed('del', h.removedLines);
      changed('add', h.addedLines);
      return;
    }
    const before = i > 0 ? CONTEXT : 0;
    const after = i < hunks.length - 1 ? CONTEXT : 0;
    const hidden = h.lines.length - before - after;
    // One hidden line takes as much room as saying so.
    if (hidden <= 1) return equal(h.lines);
    equal(h.lines.slice(0, before));
    out.push({ kind: 'fold', lines: hidden });
    equal(h.lines.slice(h.lines.length - after));
  });
  return out;
}
