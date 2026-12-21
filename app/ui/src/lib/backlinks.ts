// « Cité dans » (#1094): the notes that cite a note, a meeting, a person, a project or an extract
// (`list_backlinks`). What reloads an open list, what is remembered of it, and the snippet rule the
// fake backend shares with the core (`crates/khairan-core/src/core/backlinks.rs`).
import { memoListLabel } from './memos';
import { plainLine } from './plainLine';
import type { ScannedReference } from './references';
import type { Backlink, LinkKind, MemosChanged } from './types';

/** Notes of a page (the core's default). */
export const BACKLINKS_PAGE = 20;
/** Most notes of a page (the core's maximum). */
export const BACKLINKS_PAGE_MAX = 100;
/** Wait after an event before reading the list again: a burst reads once. */
export const BACKLINKS_RELOAD_MS = 300;

/**
 * What one `steno://memos` does to an open « Cité dans » showing `shown`: `reload` when the notes
 * citing the target may have changed (several notes at once, a deletion, a write that changed what
 * a note cites) or a listed note changed confidentiality (its title and snippet are shown another
 * way); `patch` when a listed note changed otherwise (its title and date are taken from the event);
 * `null` otherwise. A plain autosave of a note is never a reload.
 */
export function backlinksEffect(e: MemosChanged, shown: readonly Backlink[]): 'reload' | 'patch' | null {
  if (e.id === null || e.change === 'deleted' || e.links_changed) return 'reload';
  const entry = shown.find((b) => b.memo_id === e.id);
  if (!entry || !e.memo) return null;
  return e.memo.confidential !== entry.confidential ? 'reload' : 'patch';
}

/** `shown` with the note of `e` named and dated as the event says ([`backlinksEffect`] `patch`). */
export function patchBacklinks(shown: readonly Backlink[], e: MemosChanged, lang: string): Backlink[] {
  const m = e.memo;
  if (!m) return [...shown];
  return shown.map((b) => (b.memo_id === m.id ? { ...b, title: memoListLabel(m, lang), updated_at: m.updated_at } : b));
}

const COLLAPSED_KEY = 'steno.backlinks.collapsed';

function collapsedKinds(): Partial<Record<LinkKind, boolean>> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(COLLAPSED_KEY) ?? '{}');
    return v && typeof v === 'object' ? (v as Partial<Record<LinkKind, boolean>>) : {};
  } catch {
    return {};
  }
}

/** Whether the user folded « Cité dans » on the pages of `kind` (open by default). */
export function backlinksCollapsed(kind: LinkKind): boolean {
  return collapsedKinds()[kind] === true;
}

/** Remembers, for the pages of `kind`, whether « Cité dans » is folded. */
export function setBacklinksCollapsed(kind: LinkKind, collapsed: boolean): void {
  try {
    localStorage.setItem(COLLAPSED_KEY, JSON.stringify({ ...collapsedKinds(), [kind]: collapsed }));
  } catch {
    // Storage full or refused: the state is not remembered.
  }
}

/** Characters of a snippet, `…` included. */
const SNIPPET_CHARS = 200;
/** Characters of a snippet before the reference, at most. */
const BEFORE_CHARS = 80;
/** Put before the reference, to find it again once the line is read as plain text. */
const MARK = '\u{E000}';

/** `s` cut at `max` characters, `…` included, as the core's `text::truncate`. */
function truncate(s: string, max: number): string {
  const chars = [...s.trim()];
  if (chars.length <= max) return chars.join('');
  return chars.slice(0, Math.max(max - 1, 0)).join('').trimEnd() + '…';
}

/**
 * The snippet of a note citing with `r`, found in `body`: the line that holds it, as plain text
 * (references read as their labels), at most 80 characters before the reference and 200 in all,
 * `…` where it is cut. The rule of the core (`core::backlinks::snippet_of`), for the fake backend.
 * `read`: read first on both sides of the reference (`wikilinksAsText`, for one found by a wikilink;
 * given by the caller, as `./references` imports this module's callers).
 */
export function backlinkSnippet(body: string, r: ScannedReference, read = (line: string) => line): string {
  const lineStart = body.lastIndexOf('\n', r.from - 1) + 1;
  const nl = body.indexOf('\n', r.to);
  const line = body.slice(lineStart, nl < 0 ? body.length : nl);
  const at = r.from - lineStart;
  const plain = plainLine(read(line.slice(0, at)) + MARK + read(line.slice(at)));
  const split = plain.indexOf(MARK);
  if (split < 0) return truncate(plain.replaceAll(MARK, ''), SNIPPET_CHARS);
  const before = plain.slice(0, split);
  const after = plain.slice(split + MARK.length);
  let head = before;
  let cut = false;
  const chars = [...head];
  if (chars.length > BEFORE_CHARS) {
    const tail = chars.slice(chars.length - BEFORE_CHARS).join('');
    // From the next word: never half of one.
    const space = tail.indexOf(' ');
    head = space >= 0 && tail.slice(space + 1).trim() ? tail.slice(space + 1) : tail;
    cut = true;
  }
  if (cut) head = '…' + head.trimStart();
  const room = Math.max(SNIPPET_CHARS - [...head].length, 1);
  const tail = truncate(after, room);
  const joint = /\s$/.test(before) || /^\s/.test(after) ? ' ' : '';
  return (head.trimEnd() + joint + tail).trim();
}
