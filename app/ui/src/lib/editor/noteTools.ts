// Editor tools for notes (#1174):
// - Find & replace skipping the protected parts of `steno:` references (labels stay searchable and
//   editable; the opening bracket and the address are never matched, and a replacement that would
//   break a reference is skipped), with viewport-bounded CodeMirror 6 highlights.
// - ATX heading outline (skipping fenced code blocks).
// - Word and character counter (counting visible reference labels rather than `steno:` addresses).
import { RangeSetBuilder, StateEffect, StateField, type Extension, type Text } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { escapeLabel, scanFileLine, scanFileReferences, scanLine, scanNamed, scanNamedLine, scanReferences } from '../references';

/** A `steno:` reference or attached-file link, as find and replace protects it. */
export type ReferenceSpan = {
  /** Start of the whole reference (its `[`, or the `!` of `![`). */
  from: number;
  /** The raw label between the brackets. */
  labelFrom: number;
  labelTo: number;
  /** End of the whole reference (after its `)`). */
  to: number;
  /**
   * Start of the run of `\` and `!` right before `from`: a replacement ending inside it could
   * escape the opening bracket or turn a link into an embed, so such matches are checked too.
   */
  guardFrom: number;
  embed: boolean;
  /** Its grammar: a `steno:` reference, a `steno:file/<id>` link, or what is not here yet (`steno:note/~<uid>`). */
  scan: typeof scanLine | typeof scanFileLine | typeof scanNamedLine;
};

export type MatchRange = {
  from: number;
  to: number;
  /** True when the match sits inside a `steno:` reference label (`[label](steno:...)`). */
  inReferenceLabel?: boolean;
  /**
   * The reference a replacement of this match could break: the one whose label holds the match,
   * or the one the match ends right before.
   */
  reference?: ReferenceSpan;
};

export type NoteHeading = {
  level: number;
  text: string;
  /** UTF-16 offset of the heading line start in the document. */
  from: number;
};

export type TextStats = {
  words: number;
  chars: number;
};

/** Longest run of `\` and `!` looked at before a reference (more cannot come from a sane note). */
const GUARD_SCAN = 64;

function guardStart(doc: string, from: number): number {
  let g = from;
  while (g > 0 && from - g < GUARD_SCAN) {
    const c = doc.charCodeAt(g - 1);
    if (c !== 0x5c && c !== 0x21) break;
    g--;
  }
  return g;
}

/**
 * Returns the `steno:` reference and file links of `doc`, sorted by position. Their opening
 * `[` / `![` and their `](steno:...)` address are protected; their label stays searchable.
 * Fast-paths to `[]` when `doc` contains no `(steno:`.
 */
function referenceSpans(doc: string): ReferenceSpan[] {
  if (!doc.includes('(steno:')) return [];
  const spans = (found: { from: number; to: number; labelFrom: number; labelTo: number; embed: boolean }[], scan: ReferenceSpan['scan']) =>
    found.map((r) => ({ from: r.from, labelFrom: r.labelFrom, labelTo: r.labelTo, to: r.to, guardFrom: guardStart(doc, r.from), embed: r.embed, scan }));
  return [
    ...spans(scanReferences(doc), scanLine),
    ...spans(scanFileReferences(doc), scanFileLine),
    ...spans(scanNamed(doc), scanNamedLine),
  ].sort((a, b) => a.from - b.from);
}

/** Characters whose lower case is longer than themselves (U+0130 `İ` → `i̇`), mapped to one unit. */
const EXPANDING_LOWER = /İ/g;

/**
 * Lower-cases `text` keeping every character at its UTF-16 offset, so a match found in the result
 * is at the same place in `text`. `toLowerCase` lengthens `İ` (U+0130) into `i` + a combining
 * dot, which would shift every later offset: it folds to plain `i` instead. Other characters fold
 * as `toLowerCase` does (accents are kept: `é` does not match `e`).
 */
export function foldCase(text: string): string {
  const lower = text.toLowerCase();
  // No Unicode character lower-cases to fewer UTF-16 units, so equal lengths mean aligned offsets.
  if (lower.length === text.length) return lower;
  const folded = text.replace(EXPANDING_LOWER, 'i').toLowerCase();
  if (folded.length === text.length) return folded;
  // A newer Unicode version added another such character: fold it per code point.
  let out = '';
  for (const ch of text) {
    const l = ch.toLowerCase();
    out += l.length === ch.length ? l : ch;
  }
  return out;
}

/**
 * Finds the non-overlapping matches of `query` in `doc`, skipping the protected parts of `steno:`
 * references (the opening `[` / `![` and the `](steno:...)` address) while still matching inside
 * their labels. `limit` stops the search after that many matches (the find bar's counter).
 */
export function findNoteMatches(doc: string, query: string, opts: { matchCase?: boolean; limit?: number } = {}): MatchRange[] {
  if (!query || !doc) return [];
  const matchCase = !!opts.matchCase;
  const limit = opts.limit ?? Infinity;
  const hay = matchCase ? doc : foldCase(doc);
  const needle = matchCase ? query : foldCase(query);
  if (!needle) return [];

  const spans = referenceSpans(doc);
  let spanIdx = 0;
  const out: MatchRange[] = [];
  let pos = 0;

  while (out.length < limit && pos <= hay.length - needle.length) {
    const found = hay.indexOf(needle, pos);
    if (found === -1) break;
    const end = found + needle.length;

    // Advance past references ending at or before `found`.
    while (spanIdx < spans.length && spans[spanIdx].to <= found) spanIdx++;

    let blocked = false;
    let reference: ReferenceSpan | undefined;
    let inReferenceLabel = false;
    for (let k = spanIdx; k < spans.length; k++) {
      const s = spans[k];
      if (s.guardFrom > end) break;
      // Never touch the opening `[` / `![` nor the `](steno:...)` address.
      if ((found < s.labelFrom && end > s.from) || (found < s.to && end > s.labelTo)) {
        blocked = true;
        break;
      }
      if (found >= s.labelFrom && end <= s.labelTo) {
        inReferenceLabel = true;
        reference = s;
        break;
      }
      if (end >= s.guardFrom && end <= s.from) {
        reference = s;
        break;
      }
    }
    if (blocked) {
      pos = found + 1;
      continue;
    }

    const m: MatchRange = { from: found, to: end };
    if (inReferenceLabel) m.inReferenceLabel = true;
    if (reference) m.reference = reference;
    out.push(m);
    pos = end;
  }
  return out;
}

/** What replacing matches would change, and how many matches were left alone to keep links working. */
export type ReplacePlan = {
  changes: { from: number; to: number; insert: string }[];
  /** Matches not replaced because the result would break a `steno:` reference. */
  skipped: number;
};

/** Text put in place of a match: escaped inside a reference label so the label still parses. */
function replacementText(replacement: string, m: MatchRange): string {
  return m.inReferenceLabel ? escapeLabel(replacement) : replacement;
}

/**
 * Whether replacing `group` (matches sharing `ref`) leaves `ref` a reference with the same
 * address, the same kind (link or embed) and a label within its length limit. Only a small window
 * is rebuilt (the reference and a little context before it), never the whole note.
 */
function referenceSurvives(doc: Text, ref: ReferenceSpan, group: readonly MatchRange[], replacement: string): boolean {
  if (group.some((m) => m.inReferenceLabel) && /[\n\r`]/.test(replacement)) return false;
  let start = ref.guardFrom;
  for (const m of group) start = Math.min(start, m.from);
  const lineFrom = doc.lineAt(start).from;
  start = Math.max(lineFrom, start - GUARD_SCAN);
  let win = '';
  let at = start;
  let refFrom = -1;
  for (const m of group) {
    if (refFrom < 0 && m.from >= ref.from) refFrom = win.length + (ref.from - at);
    win += doc.sliceString(at, m.from) + replacementText(replacement, m);
    at = m.to;
  }
  if (refFrom < 0) refFrom = win.length + (ref.from - at);
  win += doc.sliceString(at, ref.to);
  const address = doc.sliceString(ref.labelTo, ref.to);
  return ref
    .scan(win, 0, false)
    .some((r) => r.to === win.length && r.from === refFrom && r.embed === ref.embed && win.slice(r.labelTo) === address);
}

/**
 * Plans replacing `matches` by `replacement`: a match inside a reference label is escaped (`\`,
 * `[`, `]`), and every match whose replacement would break a reference (an escaped opening
 * bracket, an unparseable or too long label, a link turned into an embed…) is left as it is.
 */
export function planNoteReplacements(doc: Text, matches: readonly MatchRange[], replacement: string): ReplacePlan {
  const refused = new Set<ReferenceSpan>();
  const groups = new Map<ReferenceSpan, MatchRange[]>();
  for (const m of matches) {
    if (!m.reference) continue;
    const g = groups.get(m.reference);
    if (g) g.push(m);
    else groups.set(m.reference, [m]);
  }
  for (const [ref, group] of groups) {
    if (!referenceSurvives(doc, ref, group, replacement)) refused.add(ref);
  }
  const changes: ReplacePlan['changes'] = [];
  let skipped = 0;
  for (const m of matches) {
    if (m.reference && refused.has(m.reference)) {
      skipped++;
      continue;
    }
    changes.push({ from: m.from, to: m.to, insert: replacementText(replacement, m) });
  }
  return { changes, skipped };
}

/** Replaces a single match as one undoable editor transaction. False when it would break a reference. */
export function replaceNoteMatch(view: EditorView, match: MatchRange, replacement: string): boolean {
  const { changes } = planNoteReplacements(view.state.doc, [match], replacement);
  if (changes.length === 0) return false;
  const [change] = changes;
  view.dispatch({
    changes: change,
    selection: { anchor: change.from + change.insert.length },
    scrollIntoView: true,
    userEvent: 'input',
  });
  return true;
}

/**
 * Replaces every match in `matches` in a single CodeMirror transaction (one Undo step) while
 * leaving every `steno:` reference working: their addresses are never touched, and a match whose
 * replacement would break one is skipped.
 */
export function replaceAllNoteMatches(
  view: EditorView,
  matches: readonly MatchRange[],
  replacement: string,
): { replaced: number; skipped: number } {
  if (matches.length === 0) return { replaced: 0, skipped: 0 };
  const { changes, skipped } = planNoteReplacements(view.state.doc, matches, replacement);
  if (changes.length > 0) view.dispatch({ changes, userEvent: 'input' });
  return { replaced: changes.length, skipped };
}

/** What a key press in the note editor asks of the find bar, if anything. */
export type FindShortcut = 'find' | 'replace' | null;

/**
 * The find bar's shortcuts: ⌘F (⌥⌘F with replace) on macOS, Ctrl+F and Ctrl+H elsewhere. On macOS
 * Ctrl+F and Ctrl+H are the editor's Emacs-style keys (cursor right, delete backward) and stay so.
 */
export function noteFindShortcut(
  e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'> & { code?: string },
  mac: boolean,
): FindShortcut {
  if (e.shiftKey) return null;
  const key = e.key.toLowerCase();
  if (mac) {
    if (!e.metaKey || e.ctrlKey) return null;
    // ⌥ changes `key` on a Mac keyboard (⌥F gives `ƒ`): fall back to the physical key.
    if (key === 'f' || (e.altKey && e.code === 'KeyF')) return e.altKey ? 'replace' : 'find';
    return null;
  }
  if (!e.ctrlKey || e.metaKey) return null;
  if (key === 'f') return e.altKey ? 'replace' : 'find';
  if (key === 'h' && !e.altKey) return 'replace';
  return null;
}

/** Extracts ATX Markdown headings (`#`..`######`), ignoring fenced code blocks. Zero per-line regex on normal lines. */
export function extractHeadings(doc: string): NoteHeading[] {
  if (!doc || !doc.includes('#')) return [];
  const out: NoteHeading[] = [];
  let fenceChar = 0; // 0 = none, 0x60 = '`', 0x7e = '~'
  let fenceLen = 0;
  let offset = 0;
  const len = doc.length;

  while (offset <= len) {
    const nl = doc.indexOf('\n', offset);
    const lineEnd = nl === -1 ? len : nl;

    // Skip up to 3 leading spaces.
    let p = offset;
    let spaces = 0;
    while (p < lineEnd && spaces < 3 && doc.charCodeAt(p) === 0x20) {
      p++;
      spaces++;
    }
    if (p < lineEnd) {
      const ch = doc.charCodeAt(p);
      if (fenceChar !== 0) {
        if (ch === fenceChar) {
          let q = p;
          while (q < lineEnd && doc.charCodeAt(q) === fenceChar) q++;
          if (q - p >= fenceLen) {
            let tail = q;
            while (tail < lineEnd && (doc.charCodeAt(tail) === 0x20 || doc.charCodeAt(tail) === 0x09)) tail++;
            if (tail === lineEnd) {
              fenceChar = 0;
              fenceLen = 0;
            }
          }
        }
      } else if (ch === 0x60 || ch === 0x7e) {
        let q = p;
        while (q < lineEnd && doc.charCodeAt(q) === ch) q++;
        if (q - p >= 3 && (ch === 0x7e || doc.indexOf('`', q) === -1 || doc.indexOf('`', q) >= lineEnd)) {
          fenceChar = ch;
          fenceLen = q - p;
        }
      } else if (ch === 0x23) {
        let q = p;
        while (q < lineEnd && doc.charCodeAt(q) === 0x23 && q - p < 7) q++;
        const level = q - p;
        if (level <= 6 && (q === lineEnd || doc.charCodeAt(q) === 0x20 || doc.charCodeAt(q) === 0x09)) {
          const raw = doc.slice(q, lineEnd).replace(/[ \t]+#+[ \t]*$/, '').trim();
          const cleaned = cleanHeadingText(raw);
          if (cleaned) out.push({ level, text: cleaned, from: offset });
        }
      }
    }

    if (nl === -1) break;
    offset = nl + 1;
  }
  return out;
}

/** Turns Markdown link syntax inside a heading into its readable label. */
function cleanHeadingText(raw: string): string {
  return raw
    .replace(/!?\[((?:\\.|[^\]])*)\]\([^)\n]*\)/g, (_m, label: string) => label.replace(/\\([\\[\]])/g, '$1'))
    .replace(/[*_`~]/g, '')
    .trim();
}

/** End (the `)`) of a `](steno:...)` address starting at the `]` at `i`, or -1. */
function addressEnd(text: string, i: number): number {
  if (!text.startsWith('(steno:', i + 1)) return -1;
  const close = text.indexOf(')', i + 8);
  if (close === -1) return -1;
  const nl = text.indexOf('\n', i + 8);
  return nl === -1 || nl > close ? close : -1;
}

const isSpace = (c: number) => c === 0x20 || (c >= 0x09 && c <= 0x0d);

/**
 * Code units the fast pass counts by itself: each is one character on its own and cannot join its
 * neighbours (ASCII, Latin, Greek, Cyrillic, punctuation, currency signs). Anything else (combining
 * marks, emoji, CJK, Indic and other scripts, zero-width joiners…) goes to `Intl.Segmenter`.
 */
function isSimpleCode(code: number): boolean {
  return (
    code < 0x300 ||
    (code >= 0x370 && code <= 0x482) ||
    (code >= 0x48a && code <= 0x52f) ||
    (code >= 0x2010 && code <= 0x205f) ||
    (code >= 0x20a0 && code <= 0x20cf)
  );
}

function isWordCode(code: number): boolean {
  // Fast ASCII check: 0-9, A-Z, a-z.
  if (code < 128) {
    return (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  }
  // Latin-1 / Latin Extended letters (French accents, ligatures, etc.), Greek and Cyrillic.
  if (code >= 0xc0 && code <= 0x24f) return code !== 0xd7 && code !== 0xf7;
  return code >= 0x370 && code <= 0x52f;
}

type Segmenters = { graphemes: Intl.Segmenter; words: Intl.Segmenter };
let segmenters: Segmenters | null | undefined;

/** `Intl.Segmenter` (WebKit on macOS and Linux, WebView2 on Windows), or null where missing. */
function getSegmenters(): Segmenters | null {
  if (segmenters === undefined) {
    try {
      segmenters =
        typeof Intl !== 'undefined' && typeof Intl.Segmenter === 'function'
          ? { graphemes: new Intl.Segmenter(undefined, { granularity: 'grapheme' }), words: new Intl.Segmenter(undefined, { granularity: 'word' }) }
          : null;
    } catch {
      segmenters = null;
    }
  }
  return segmenters;
}

const COMBINING = /[\p{M}‌‍︀-️]/u;
const SKIN_TONE = /[\u{1f3fb}-\u{1f3ff}]/u;
const LETTER_OR_DIGIT = /[\p{L}\p{N}]/u;
/** Scripts written without spaces: each character counts as a word without a segmenter. */
const NO_SPACE_SCRIPT = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;

/** Words and characters of a token without `Intl.Segmenter`: close enough for a counter (exported for tests). */
export function countComplexFallback(token: string): TextStats {
  let words = 0;
  let chars = 0;
  let inWord = false;
  let joined = false;
  for (const ch of token) {
    if (joined || COMBINING.test(ch) || SKIN_TONE.test(ch)) {
      // Part of the previous character: an accent, an emoji modifier or what a ZWJ joins.
      joined = ch === '‍';
      continue;
    }
    chars++;
    if (NO_SPACE_SCRIPT.test(ch)) {
      words++;
      inWord = false;
    } else if (LETTER_OR_DIGIT.test(ch)) {
      if (!inWord) words++;
      inWord = true;
    } else inWord = false;
  }
  return { words, chars };
}

/**
 * Words and characters of `tokens` (runs of text without spaces). They are segmented as one text
 * joined by line breaks (always a boundary, one character and no word each), which is several
 * times faster than one `segment` call per token.
 */
function countComplex(tokens: readonly string[]): TextStats {
  if (tokens.length === 0) return { words: 0, chars: 0 };
  const seg = getSegmenters();
  if (!seg) {
    let words = 0;
    let chars = 0;
    for (const token of tokens) {
      const s = countComplexFallback(token);
      words += s.words;
      chars += s.chars;
    }
    return { words, chars };
  }
  const text = tokens.join('\n');
  let chars = 1 - tokens.length;
  for (const _ of seg.graphemes.segment(text)) chars++;
  let words = 0;
  for (const w of seg.words.segment(text)) if (w.isWordLike) words++;
  return { words, chars };
}

/**
 * Counts words and characters in `text`, skipping hidden `](steno:...)` reference addresses so
 * links count by their visible label. Characters are what the user sees (an emoji or a letter
 * with a combining accent is one) and words follow `Intl.Segmenter` (a Chinese sentence holds
 * several). A single pass handles ASCII, Latin, Greek and Cyrillic text; only the
 * whitespace-separated tokens holding other characters go through `Intl.Segmenter`, so a 1 MiB
 * note stays within a few milliseconds.
 */
export function countWordsAndChars(text: string): TextStats {
  const len = text.length;
  if (len === 0) return { words: 0, chars: 0 };
  const hasSteno = text.includes('(steno:');
  let words = 0;
  let chars = 0;
  let inWord = false;
  // The token (run of non-space text) being read, and what the fast pass counted for it so far.
  let tokenStart = 0;
  let tokenWords = 0;
  let tokenChars = 0;
  /** Tokens holding characters the fast pass cannot count, segmented together at the end. */
  const complex: string[] = [];

  for (let i = 0; i < len; i++) {
    const code = text.charCodeAt(i);
    // Skip `](steno:...)` reference destinations inline without running a second scanner pass.
    if (hasSteno && code === 0x5d) {
      const close = addressEnd(text, i);
      if (close !== -1) {
        inWord = false;
        i = close;
        tokenStart = close + 1;
        tokenWords = 0;
        tokenChars = 0;
        continue;
      }
    }
    if (isSpace(code)) {
      chars++;
      inWord = false;
      tokenStart = i + 1;
      tokenWords = 0;
      tokenChars = 0;
      continue;
    }
    if (!isSimpleCode(code)) {
      // The whole token goes to the segmenter, instead of what the fast pass counted of it.
      let end = i;
      while (end < len) {
        const c = text.charCodeAt(end);
        if (isSpace(c) || (hasSteno && c === 0x5d && addressEnd(text, end) !== -1)) break;
        end++;
      }
      complex.push(text.slice(tokenStart, end));
      chars -= tokenChars;
      words -= tokenWords;
      inWord = false;
      tokenStart = end;
      tokenWords = 0;
      tokenChars = 0;
      i = end - 1;
      continue;
    }
    chars++;
    tokenChars++;
    const w = isWordCode(code);
    if (w && !inWord) {
      words++;
      tokenWords++;
    }
    inWord = w;
  }
  const rest = countComplex(complex);
  return { words: words + rest.words, chars: chars + rest.chars };
}

// ---------------------------------------------------------------- CodeMirror 6 highlight extension

export type FindHighlightState = {
  matches: readonly MatchRange[];
  active: number;
};

export const setFindHighlights = StateEffect.define<FindHighlightState>();

const findHighlightField = StateField.define<FindHighlightState>({
  create: () => ({ matches: [], active: -1 }),
  update(value, tr) {
    for (const e of tr.effects) {
      if (e.is(setFindHighlights)) return e.value;
    }
    // Clear stale ranges when the document changes until the debounced re-search updates them.
    if (tr.docChanged && value.matches.length > 0) {
      return { matches: [], active: -1 };
    }
    return value;
  },
});

const matchMark = Decoration.mark({ class: 'cm-note-match' });
const activeMatchMark = Decoration.mark({ class: 'cm-note-match cm-note-match-current' });

/** Binary search for the first match whose `to > pos`. */
function firstMatchAfter(matches: readonly MatchRange[], pos: number): number {
  let lo = 0;
  let hi = matches.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (matches[mid].to <= pos) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

function buildVisibleMatchDecorations(view: EditorView): DecorationSet {
  const { matches, active } = view.state.field(findHighlightField);
  if (matches.length === 0) return Decoration.none;
  const builder = new RangeSetBuilder<Decoration>();
  const docLen = view.state.doc.length;
  let lastTo = 0;

  for (const { from: vFrom, to: vTo } of view.visibleRanges) {
    let idx = firstMatchAfter(matches, vFrom);
    while (idx < matches.length) {
      const m = matches[idx];
      if (m.from >= vTo) break;
      const from = Math.max(m.from, lastTo);
      const to = Math.min(m.to, docLen);
      if (from < to) {
        builder.add(from, to, idx === active ? activeMatchMark : matchMark);
        lastTo = to;
      }
      idx++;
    }
  }
  return builder.finish();
}

const findHighlightPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildVisibleMatchDecorations(view);
    }
    update(update: ViewUpdate) {
      if (
        update.viewportChanged ||
        update.docChanged ||
        update.transactions.some((tr) => tr.effects.some((e) => e.is(setFindHighlights)))
      ) {
        this.decorations = buildVisibleMatchDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations },
);

const findHighlightTheme = EditorView.baseTheme({
  '.cm-note-match': {
    backgroundColor: 'color-mix(in srgb, var(--warn, #eab308) 32%, transparent)',
    borderRadius: '2px',
  },
  '.cm-note-match-current': {
    backgroundColor: 'color-mix(in srgb, var(--accent) 34%, transparent)',
    outline: '1px solid var(--accent)',
    borderRadius: '2px',
  },
});

/** CodeMirror 6 extension that highlights only visible find matches in O(log M + visible). */
export function noteFindExtension(): Extension {
  return [findHighlightField, findHighlightPlugin, findHighlightTheme];
}
