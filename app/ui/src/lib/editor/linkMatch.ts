// The reference menu's match, as the core computes it (`crates/khairan-core/src/core/link_match.rs`
// and `text::normalize`): every word typed is the start of a word of the title, without case,
// accents and punctuation, with one typo tolerated in one word of 4 characters or more. The menu
// uses it to narrow the core's last answer while the user types, instead of asking again.
import type { LinkTarget } from '../types';

/** UTF-16 units read before the cursor to find a `[[` or `@` trigger (`referenceMenu.ts`). */
export const TRIGGER_SCAN = 64;
/** UTF-16 units read on each side of the cursor to find the reference it is in. */
export const REFERENCE_SCAN = 2_000;
/** Targets the menu asks the core for (`noteHost`): an answer with fewer holds every match. */
export const FIND_LIMIT = 20;

/** Shortest query word a typo is tolerated in, in characters (`MIN_TYPO_CHARS`). */
const MIN_TYPO_CHARS = 4;

/** Rust's `char::is_alphanumeric`: Alphabetic, or a number (Nd, Nl, No). */
const ALPHANUMERIC = /^[\p{Alphabetic}\p{N}]$/u;
/** `unicode_normalization::char::is_combining_mark`: General_Category Mark. */
const MARK = /^\p{M}$/u;

/** TypeScript port of `text::normalize` for matching: NFD without marks, œ→oe, æ→ae, ’ and ' as spaces,
 *  letters, digits, - and _ kept, lowercase, other runs as one space, - and _ trimmed at word ends. */
export function linkKey(s: string): string {
  let out = '';
  let lastSpace = true;
  for (let c of s.normalize('NFD')) {
    if (MARK.test(c)) continue;
    if (c === 'œ' || c === 'Œ' || c === 'æ' || c === 'Æ') {
      out += c === 'œ' || c === 'Œ' ? 'oe' : 'ae';
      lastSpace = false;
      continue;
    }
    if (c === '’' || c === "'") c = ' ';
    if (ALPHANUMERIC.test(c)) {
      // One character at a time, as Rust's `char::to_lowercase`: no final sigma.
      out += c.toLowerCase();
      lastSpace = false;
    } else if (c === '-' || c === '_') {
      out += c;
      lastSpace = false;
    } else if (!lastSpace) {
      out += ' ';
      lastSpace = true;
    }
  }
  return out
    .trim()
    .split(' ')
    .map((w) => w.replace(/^[-_]+|[-_]+$/g, ''))
    .filter(Boolean)
    .join(' ');
}

/** A word as its characters (code points), as Rust's `Vec<char>`. */
type Word = string[];

const wordsOf = (key: string): Word[] =>
  key
    .split(/\s+/)
    .filter(Boolean)
    .map((w) => Array.from(w));

/** The normalized words of what the user typed (`LinkQuery::new`). */
const queryWords = (query: string): Word[] => wordsOf(linkKey(query));

const same = (a: Word, b: Word, from: number, at: number) => {
  if (a.length - from !== b.length - at) return false;
  for (let i = 0; i < a.length - from; i++) if (a[from + i] !== b[at + i]) return false;
  return true;
};

/** Whether `word` is the start of `key`. */
const startsWith = (key: Word, word: Word) => word.length <= key.length && word.every((c, i) => key[i] === c);

/** Whether `a` and `b` are at most one edit apart: an insertion, a deletion, a substitution or the
 *  swap of two adjacent characters. */
function oneEdit(a: Word, b: Word): boolean {
  const [short, long] = a.length <= b.length ? [a, b] : [b, a];
  let i = 0;
  while (i < short.length && short[i] === long[i]) i++;
  if (i === short.length) return long.length - short.length <= 1;
  switch (long.length - short.length) {
    case 0:
      return (
        same(short, long, i + 1, i + 1) ||
        (i + 1 < short.length && short[i] === long[i + 1] && short[i + 1] === long[i] && same(short, long, i + 2, i + 2))
      );
    case 1:
      return same(short, long, i, i + 1);
    default:
      return false;
  }
}

/** Whether one edit turns `word` into a start of `key` whose length is that of `word`, one less or
 *  one more. */
function nearStart(key: Word, word: Word): boolean {
  for (let n = Math.max(0, word.length - 1); n <= word.length + 1; n++)
    if (n <= key.length && oneEdit(word, key.slice(0, n))) return true;
  return false;
}

/** `LinkQuery::score` on words already split. */
function scoreWords(query: Word[], key: Word[]): 0 | 1 | null {
  let typo = false;
  for (const word of query) {
    if (key.some((k) => startsWith(k, word))) continue;
    if (typo || word.length < MIN_TYPO_CHARS || !key.some((k) => nearStart(k, word))) return null;
    typo = true;
  }
  return typo ? 1 : 0;
}

/** Port of `LinkQuery::score` (`core/link_match.rs`): 0 exact, 1 one typo (word ≥ 4 chars), null no match.
 *  `key` is already `linkKey`ed. */
export function linkScore(query: string, key: string): 0 | 1 | null {
  return scoreWords(queryWords(query), wordsOf(key));
}

/**
 * Whether the core may match `target` on more than its title: a person on any spelling merged into
 * them, a note with neither title nor text on its date in both languages (« Note du … » and "Note
 * of …"). Its score on the title is then only an upper bound of the core's.
 */
const hiddenKey = (target: LinkTarget) => target.kind === 'person' || (target.kind === 'note' && /^Note (du|of) /.test(target.title));

/**
 * The options still valid for `query`, in the core's order, or null when only the core can tell:
 * 1. `prev` is incomplete: the core's answer reached its limit, so targets past it are unknown;
 * 2. `query` does not start with `prev.query`;
 * 3. `query` does not keep the words of `prev.query`: fewer words, a word before the last one
 *    changed, or the last one is not the start of the word now in its place;
 * 4. the last word of `prev.query` was shorter than 4 characters and now reaches 4 (a typo may now
 *    match);
 * 5. a target the core may match on more than its title (a person, an untitled note) is no longer
 *    an exact match on its title;
 * 6. a target that matched exactly now matches with a typo (the core moves it behind the exact ones);
 * 7. nothing would be left.
 */
export function narrowTargets(
  prev: { query: string; found: readonly LinkTarget[]; complete: boolean },
  query: string,
): LinkTarget[] | null {
  if (!prev.complete || !query.startsWith(prev.query)) return null;
  const before = queryWords(prev.query);
  const after = queryWords(query);
  // Typing after the query keeps its words and lets its last one grow (a target matching the new
  // query then matches the old one, so the core gave it).
  if (after.length < before.length) return null;
  for (let i = 0; i < before.length - 1; i++) if (!same(before[i], after[i], 0, 0)) return null;
  if (before.length) {
    const last = before[before.length - 1];
    const grown = after[before.length - 1];
    if (!startsWith(grown, last)) return null;
    // A word reaching 4 characters may now match with a typo, which its start could not.
    if (last.length < MIN_TYPO_CHARS && grown.length >= MIN_TYPO_CHARS) return null;
  }
  const kept: LinkTarget[] = [];
  for (const target of prev.found) {
    const key = wordsOf(linkKey(target.title));
    const now = scoreWords(after, key);
    if (hiddenKey(target)) {
      // An exact match on the title is exact for the core too, before and now; anything else
      // only the core can tell.
      if (now !== 0) return null;
    } else if (now === null) {
      continue;
    } else if (now !== scoreWords(before, key)) {
      // An exact match became a typo: it moves behind the exact ones, an order the core keeps.
      return null;
    }
    kept.push(target);
  }
  return kept.length ? kept : null;
}
