// Tags on meetings (#1034): the same rules as the core (`crates/khairan-inbound/src/tags.rs`), for the suggestions
// while typing and the fake backend. The core cleans and checks what it saves.
import { linkKey } from './editor/linkMatch';

/** Characters of a tag. */
export const MAX_TAG_CHARS = 40;

/** A tag as kept: on one line, white space collapsed, without a leading `#`; `null` when empty. */
export function cleanTag(s: string): string | null {
  const t = s.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, ' ').replace(/\s+/g, ' ').trim().replace(/^#+/, '').trim();
  return t || null;
}

/** What tags are compared by: lowercase. */
export const tagKey = (s: string) => s.toLowerCase();

/** Case and accents aside, for the reading order and the suggestions. */
const folded = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Rust's `str` order: code point by code point (UTF-16 units sort differently past U+FFFF). */
function byCodePoint(a: string, b: string): number {
  const x = [...a];
  const y = [...b];
  for (let i = 0; i < Math.min(x.length, y.length); i++) {
    const d = x[i].codePointAt(0)! - y[i].codePointAt(0)!;
    if (d) return d;
  }
  return x.length - y.length;
}

/** Tags in reading order, as the core gives them (`db::tags::sort`): by their normalized form
 * (case, accents and punctuation aside, `text::normalize`), then by their key. */
export function sortTags(list: string[]): string[] {
  const keyed = list.map((t) => ({ t, n: linkKey(t), k: tagKey(t) }));
  return keyed.sort((a, b) => byCodePoint(a.n, b.n) || byCodePoint(a.k, b.k)).map((x) => x.t);
}

/**
 * The known tags to suggest for what is being typed: those that start with it come first, then
 * those holding it, case and accents aside; never one already `taken`; at most `max`. With nothing
 * typed, the first known tags.
 */
export function matchingTags(known: string[], draft: string, taken: string[], max = 8): string[] {
  const typed = folded(cleanTag(draft) ?? '');
  const used = new Set(taken.map(tagKey));
  const free = sortTags(known).filter((t) => !used.has(tagKey(t)));
  if (!typed) return free.slice(0, max);
  const starts = free.filter((t) => folded(t).startsWith(typed));
  const holds = free.filter((t) => !folded(t).startsWith(typed) && folded(t).includes(typed));
  return [...starts, ...holds].slice(0, max);
}

/**
 * The tags of `list_tags` that some meeting carries. A tag only notes use (`meetings: 0`) is left
 * out of what the meetings screens offer: filtering meetings by it would show nothing.
 */
export function meetingTags<T extends { meetings: number }>(list: T[] | null | undefined): T[] {
  return tagsUsedBy(list, 'meetings');
}

/** The tags of `list_tags` that some note carries: the Notes list offers only those. */
export function memoTags<T extends { memos: number }>(list: T[] | null | undefined): T[] {
  return tagsUsedBy(list, 'memos');
}

function tagsUsedBy<K extends string, T extends Record<K, number>>(list: T[] | null | undefined, key: K): T[] {
  return (list ?? []).filter((x) => x[key] > 0);
}
