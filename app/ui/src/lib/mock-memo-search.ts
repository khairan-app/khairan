// The fake backend's search in notes outside meetings, as the core's (`db::memos`, `db::search`):
// the query read as `fts_query` reads it (each run of letters and digits a quoted prefix, all of
// them required), matched on the title and the body with its references read as their labels
// (`search_body`), word by word as SQLite's `unicode61 remove_diacritics 2` tokenizer splits them,
// and ranked with FTS5's `bm25` formula. Approximations: the tokenizer's classes are read from
// this engine's Unicode tables (letters, numbers, marks and private use; SQLite's are Unicode 6.1),
// and diacritics are removed from every script (SQLite folds those of Latin-like letters).
// Kept out of `mock.ts` to be tested on its own.

/** A quoted prefix of the query: its words, the last one matched as a prefix. */
export type SearchPhrase = string[];

/** Rust's `char::is_alphanumeric`: Alphabetic, or a number. */
const QUERY_WORD = /[\p{Alphabetic}\p{N}]/u;
/** What `unicode61` keeps in a token (the rest separates them). */
const NOT_TOKEN = /[^\p{L}\p{N}\p{M}\p{Co}]+/u;

/** Lowercase, without diacritics, as the tokenizer compares. */
const foldText = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

const tokens = (s: string) => foldText(s).split(NOT_TOKEN).filter(Boolean);

/**
 * `fts_query`: the phrases of a query typed by the user, `null` when it holds no word (then it
 * matches nothing, never everything). `-` and `_` stay inside a query word, and the tokenizer then
 * splits the phrase on them.
 */
export function searchPhrases(query: string): SearchPhrase[] | null {
  const phrases = query
    .split(/[^\p{Alphabetic}\p{N}_-]+/u)
    .filter((w) => QUERY_WORD.test(w))
    .map(tokens)
    .filter((p) => p.length > 0);
  return phrases.length ? phrases : null;
}

/** A note as the index reads it: each column's tokens joined by one space, and how many there are. */
export type IndexedNote = { title: string; body: string; tokens: number };

/** Indexes a note's title and its `search_body` (the body with its references read as their labels). */
export function indexNote(title: string, searchBody: string): IndexedNote {
  const t = tokens(title);
  const b = tokens(searchBody);
  return { title: t.join(' '), body: b.join(' '), tokens: t.length + b.length };
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const phraseRegex = (p: SearchPhrase) => new RegExp(`(?<![^ ])${p.map(escape).join(' ')}`, 'g');

/**
 * The notes holding every phrase (`MATCH` with an implicit AND), as indexes into `all` with their
 * FTS5 `bm25()` with its defaults (k1 = 1.2, b = 0.75, every column weighing 1) as a score, the
 * higher the better (FTS5 orders by its opposite). `all` is every indexed note: the statistics are
 * the table's.
 */
export function searchNotes(all: IndexedNote[], phrases: SearchPhrase[]): { index: number; score: number }[] {
  const res = phrases.map(phraseRegex);
  const counts = all.map((n) => res.map((re) => (n.title.match(re)?.length ?? 0) + (n.body.match(re)?.length ?? 0)));
  const N = all.length;
  const avgdl = all.reduce((s, n) => s + n.tokens, 0) / Math.max(N, 1) || 1;
  const idf = phrases.map((_, i) => {
    const n = counts.reduce((s, c) => s + (c[i] > 0 ? 1 : 0), 0);
    const v = Math.log((N - n + 0.5) / (n + 0.5));
    return v > 0 ? v : 1e-6;
  });
  const k1 = 1.2;
  const b = 0.75;
  return counts.flatMap((c, index) => {
    if (!c.every((f) => f > 0)) return [];
    const norm = k1 * (1 - b + (b * all[index].tokens) / avgdl);
    return [{ index, score: c.reduce((s, f, i) => s + (idf[i] * f * (k1 + 1)) / (f + norm), 0) }];
  });
}

/**
 * `khairan_protocol::parse_rfc3339`: the instant of an RFC 3339 date, in whole seconds, or `null`
 * for anything else (a date without a time, a time without an offset). `T`, `t` or a space
 * between them; a leap second is read as the second before.
 */
export function rfc3339Seconds(s: string): number | null {
  const m = /^(\d{4}-\d{2}-\d{2})[Tt ](\d{2}):(\d{2}):(\d{2})(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$/.exec(s);
  if (!m) return null;
  const [, date, h, mi, sec, , offset] = m;
  const second = sec === '60' ? '59' : sec;
  const ms = Date.parse(`${date}T${h}:${mi}:${second}${offset.toUpperCase() === 'Z' ? 'Z' : offset}`);
  return Number.isNaN(ms) ? null : Math.floor(ms / 1000);
}
