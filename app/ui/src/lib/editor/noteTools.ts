// Editor tools for notes (#1174):
// - Find & replace skipping `steno:` reference addresses (labels stay searchable and editable,
//   addresses are never matched or rewritten), with viewport-bounded CodeMirror 6 highlights.
// - ATX heading outline (skipping fenced code blocks).
// - Word and character counter (counting visible reference labels rather than `steno:` addresses).
import { RangeSetBuilder, StateEffect, StateField, type ChangeSpec, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { scanFileReferences, scanReferences } from '../references';

export type MatchRange = {
  from: number;
  to: number;
  /** True when the match sits inside a `steno:` reference label (`[label](steno:...)`). */
  inReferenceLabel?: boolean;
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

type ProtectedSpan = {
  labelFrom: number;
  labelTo: number;
  addrFrom: number;
  addrTo: number;
};

/**
 * Returns sorted spans for all `steno:` reference and file links in `doc`, separating the
 * searchable/editable `[label]` from the protected `](steno:...)` address.
 * Fast-paths to `[]` when `doc` contains no `(steno:`.
 */
function referenceSpans(doc: string): ProtectedSpan[] {
  if (!doc.includes('(steno:')) return [];
  const spans: ProtectedSpan[] = [];
  for (const r of scanReferences(doc)) {
    spans.push({ labelFrom: r.labelFrom, labelTo: r.labelTo, addrFrom: r.labelTo, addrTo: r.to });
  }
  for (const f of scanFileReferences(doc)) {
    spans.push({ labelFrom: f.labelFrom, labelTo: f.labelTo, addrFrom: f.labelTo, addrTo: f.to });
  }
  spans.sort((a, b) => a.addrFrom - b.addrFrom);
  return spans;
}

/**
 * Finds all non-overlapping matches of `query` in `doc`, skipping `](steno:...)` reference
 * addresses while still matching inside reference labels.
 */
export function findNoteMatches(doc: string, query: string, opts: { matchCase?: boolean } = {}): MatchRange[] {
  if (!query || !doc) return [];
  const matchCase = !!opts.matchCase;
  const hay = matchCase ? doc : doc.toLowerCase();
  const needle = matchCase ? query : query.toLowerCase();
  if (!needle) return [];

  const spans = referenceSpans(doc);
  let spanIdx = 0;
  const out: MatchRange[] = [];
  let pos = 0;

  while (pos <= hay.length - needle.length) {
    const found = hay.indexOf(needle, pos);
    if (found === -1) break;
    const end = found + needle.length;

    // Advance past spans ending at or before `found`.
    while (spanIdx < spans.length && spans[spanIdx].addrTo <= found) spanIdx++;

    // Reject any match that overlaps a protected `](steno:...)` address span.
    let blocked = false;
    let inReferenceLabel = false;
    for (let k = spanIdx; k < spans.length; k++) {
      const s = spans[k];
      if (s.labelFrom >= end) break;
      if (found < s.addrTo && end > s.addrFrom) {
        blocked = true;
        pos = s.addrTo;
        break;
      }
      if (found >= s.labelFrom && end <= s.labelTo) {
        inReferenceLabel = true;
      }
    }
    if (blocked) continue;

    out.push(inReferenceLabel ? { from: found, to: end, inReferenceLabel: true } : { from: found, to: end });
    pos = end;
  }
  return out;
}

/** Escapes unescaped `]` when replacing inside a `[label](steno:...)` reference label. */
function safeReplacement(replacement: string, inReferenceLabel?: boolean): string {
  return inReferenceLabel ? replacement.replaceAll(']', '\\]') : replacement;
}

/** Replaces a single match as one undoable editor transaction. */
export function replaceNoteMatch(view: EditorView, match: MatchRange, replacement: string): void {
  const insert = safeReplacement(replacement, match.inReferenceLabel);
  view.dispatch({
    changes: { from: match.from, to: match.to, insert },
    selection: { anchor: match.from + insert.length },
    scrollIntoView: true,
    userEvent: 'input',
  });
}

/**
 * Replaces every match in `matches` in a single CodeMirror transaction (one Undo step) while
 * leaving every `steno:` reference address untouched.
 */
export function replaceAllNoteMatches(view: EditorView, matches: readonly MatchRange[], replacement: string): number {
  if (matches.length === 0) return 0;
  const changes: ChangeSpec[] = matches.map((m) => ({
    from: m.from,
    to: m.to,
    insert: safeReplacement(replacement, m.inReferenceLabel),
  }));
  view.dispatch({ changes, userEvent: 'input' });
  return matches.length;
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

/**
 * Counts words and characters in `text` in a single allocation-free pass, skipping hidden
 * `](steno:...)` reference addresses so links count by their visible label (< 5 ms on 1 MiB).
 */
export function countWordsAndChars(text: string): TextStats {
  const len = text.length;
  if (len === 0) return { words: 0, chars: 0 };
  const hasSteno = text.includes('(steno:');
  let words = 0;
  let chars = 0;
  let inWord = false;

  for (let i = 0; i < len; i++) {
    const code = text.charCodeAt(i);
    // Skip `](steno:...)` reference destinations inline without running a second scanner pass.
    if (hasSteno && code === 0x5d && text.startsWith('(steno:', i + 1)) {
      const close = text.indexOf(')', i + 8);
      if (close !== -1) {
        const nl = text.indexOf('\n', i + 8);
        if (nl === -1 || nl > close) {
          inWord = false;
          i = close;
          continue;
        }
      }
    }
    chars++;
    const w = isWordCode(code);
    if (w && !inWord) words++;
    inWord = w;
  }
  return { words, chars };
}

function isWordCode(code: number): boolean {
  // Fast ASCII check: 0-9, A-Z, a-z.
  if (code < 128) {
    return (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  }
  // Latin-1 / Latin Extended letters (French accents, ligatures, etc.) — no regex allocation.
  if (code >= 0xc0 && code <= 0x24f) {
    return code !== 0xd7 && code !== 0xf7;
  }
  // Greek, Cyrillic, Arabic, Hebrew, CJK, etc. (excluding common punctuation/space blocks).
  return code >= 0x370 && !(code >= 0x2000 && code <= 0x206f) && !(code >= 0x3000 && code <= 0x303f);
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
