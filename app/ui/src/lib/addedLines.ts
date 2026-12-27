// Lines added to a note by someone else than who types in it: a line of the note of the day, written from the home screen or
// from another device (#1178, #1459). Nothing that was there changed, so both are kept, and nobody has to choose.
import { minimalChange } from './minimalChange';

/** Whole lines added to a text: `text` starts with a line break, and goes at `at`, the end of a line; or it ends with one, at 0. */
type Added = { at: number; text: string };

/** `text` without the blank lines it ends with. */
function withoutLastBlanks(text: string): string {
  let end = text.length;
  while (end > 0) {
    const line = text.lastIndexOf('\n', end - 1);
    if (line < 0 || text.slice(line, end).trim()) break;
    end = line;
  }
  return text.slice(0, end);
}

/** The lines that `after` has more than `before`, all in one place, when nothing else differs; `null` otherwise. */
function addedLines(before: string, after: string): Added | null {
  const change = minimalChange(before, after);
  if (!change) return null;
  if (change.from === change.to) {
    const { from: at, insert: text } = change;
    const endsLine = (i: number) => i === before.length || before[i] === '\n';
    if (text[0] === '\n' && endsLine(at)) return { at, text };
    // The next line may begin as the added one does (`- `): the same addition, told from the end of the line above.
    const last = text.lastIndexOf('\n');
    const back = text.length - last;
    if (last > 0 && back <= at && before.slice(at - back, at) === text.slice(last)) return { at: at - back, text: text.slice(last) + text.slice(0, last) };
    if (at === 0 && before && last === text.length - 1) return { at, text };
  }
  // The core adds a line without the blank ones the text ended with.
  const kept = withoutLastBlanks(before);
  if (!kept.trim()) return after.trim() ? { at: before.length, text: `\n\n${after}` } : null;
  const more = after.startsWith(kept) ? after.slice(kept.length) : '';
  return more[0] === '\n' && more.trim() ? { at: before.length, text: more } : null;
}

/**
 * `mine`, typed from `before`, with the lines that `after` has more than `before`: after what was typed at the same place.
 * `null` when `after` differs by anything else, or when they were added in the middle of what was typed over.
 */
export function withAddedLines(mine: string, before: string, after: string): string | null {
  const added = addedLines(before, after);
  if (!added) return null;
  if (added.text[0] !== '\n') return added.text + mine;
  const typed = minimalChange(before, mine);
  let { at } = added;
  if (typed && at >= typed.to) at += mine.length - before.length;
  else if (typed && at >= typed.from) return null;
  return mine.slice(0, at) + added.text + mine.slice(at);
}
