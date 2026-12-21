// The markdown language of the note editor: `markdownLanguage` (GFM and the rest) with bounds that
// keep typing cheap in a very large note. The parser reads a whole paragraph again on every key
// typed in it, and CodeMirror only reuses an unfinished syntax tree up to its last blank line: a
// 1 MiB note without blank lines (a pasted log, one very long line) made each key cost tens of
// milliseconds. So long paragraphs are parsed in blocks whose ends depend on the text only, the
// tail of a very long line is left plain, and the whole note is parsed once, in small slices.
import { Language, ensureSyntaxTree, syntaxTreeAvailable } from '@codemirror/language';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { ViewPlugin, type EditorView, type ViewUpdate } from '@codemirror/view';
import { codeBlocks } from './codeBlocks';

/** UTF-16 units of a block read for inline markup: past them, a longer line shows as plain text. */
export const LONG_BLOCK = 20_000;
/** Lines a paragraph keeps before one of its lines may start a new block. */
export const SPLIT_MIN_LINES = 16;
/**
 * Lines after which any paragraph line may start a new block, not only one in 16; the line must
 * still be one `mayCut` accepts. A line holding `|` never is, so a table, whose rows all hold one,
 * is never cut.
 */
export const SPLIT_MAX_LINES = 1_000;
/** Longest slice of the background parse, in milliseconds: a key typed meanwhile waits at most that. */
const PARSE_SLICE_MS = 8;
/** Pause between two slices where `requestIdleCallback` is missing (WebKit). */
const PARSE_PAUSE_MS = 10;

/** GFM's delimiter row (`| --- | :-: |`), which makes the lines before and after it a table. */
const DELIMITER_ROW = /^\|?(\s*:?-+:?\s*\|)+(\s*:?-+:?\s*)?$/;
/**
 * The start of a line (after any `>` or list markers) that could begin a block of its own: HTML,
 * a quote, a setext underline, a list item, a thematic break, a heading, a fence or a link
 * definition. Inside a paragraph CommonMark reads such a line as text (or as the paragraph's
 * underline); cut there, it would start that block. `**Alice** : …`, `*Note*`, `#tag` or a
 * transcript's `[00:00:01]` start no block and stay eligible.
 */
const MAY_START_BLOCK =
  /^[ \t]*(?:[<>]|=+[ \t]*$|-+[ \t]*$|[-+*](?:[ \t]|$)|([-*_])(?:[ \t]*\1){2,}[ \t]*$|#{1,6}(?:[ \t]|$)|`{3,}|~{3,}|\d{1,9}[.)](?:\s|$)|\[[^\]]*\]:)/;
/** A next line that makes the line before it part of a block: a setext underline or a delimiter row. */
const UNDERLINE = /^(?:=+|-+)[ \t]*$/;

/**
 * Whether a paragraph line may start a new block: about one line in 16, chosen by its first
 * characters and its length. As it depends on the line alone, typing elsewhere, even a line break,
 * leaves the other blocks where they were, so the parser can reuse them.
 */
export function startsBlock(text: string): boolean {
  let h = text.length | 0;
  for (let i = 0, n = Math.min(text.length, 32); i < n; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x5bd1e995);
  return h >>> 28 === 0;
}

/** What the `@lezer/markdown` extension below reads of the parser's objects. */
type MarkdownExtension = {
  remove?: string[];
  parseBlock?: {
    name: string;
    endLeaf(cx: { peekLine(): string }, line: { text: string; pos: number }, leaf: { content: string }): boolean;
  }[];
  parseInline?: { name: string; before: string; parse(cx: { offset: number; end: number }, next: number, pos: number): number }[];
};

/** Lines seen in each block being parsed, and whether it is a table (its second line a delimiter row). */
const leaves = new WeakMap<object, { lines: number; table: boolean }>();

/**
 * Whether the paragraph may end before `line` without changing what the lines are: `line` would
 * not start another block nor hold a pipe, and the line after it does not make it a heading or a
 * table's header.
 * A lazy continuation line of a quote (one without `>`) may still start the new paragraph outside
 * the quote: the tree changes, but nothing shows, as the quote's look is drawn per `>` line.
 */
function mayCut(cx: { peekLine(): string }, content: string): boolean {
  // A line with a pipe may be a table's header: a table can follow a paragraph whose first line has
  // none, so a cut there could hide a table that follows.
  if (MAY_START_BLOCK.test(content.slice(0, 1_100)) || content.includes('|')) return false;
  const next = cx.peekLine().slice(0, 1_100).replace(/^[ \t>]*/, '').trim();
  return !UNDERLINE.test(next) && !DELIMITER_ROW.test(next);
}

const longBlocks: MarkdownExtension = {
  parseBlock: [
    {
      name: 'LongParagraph',
      // Asked for each line that would continue the block.
      endLeaf: (cx, line, leaf) => {
        const content = line.text.slice(line.pos);
        let seen = leaves.get(leaf);
        if (!seen) leaves.set(leaf, (seen = { lines: 1, table: leaf.content.includes('|') && DELIMITER_ROW.test(content.trim()) }));
        seen.lines++;
        if (seen.lines > SPLIT_MAX_LINES) return mayCut(cx, content);
        // A table is never cut by its content: its rows would show as text.
        return !seen.table && seen.lines > SPLIT_MIN_LINES && startsBlock(content) && mayCut(cx, content);
      },
    },
  ],
  // Tried first at each position; past the limit it takes the rest of the block as plain text.
  parseInline: [{ name: 'LongBlockTail', before: 'Escape', parse: (cx, _next, pos) => (pos - cx.offset >= LONG_BLOCK ? cx.end : -1) }],
};

/** The parts of `@lezer/common`'s trees and fragments read below. */
type SyntaxNode = { name: string; from: number; to: number; prevSibling: SyntaxNode | null; childBefore(pos: number): SyntaxNode | null };
type Fragment = {
  from: number;
  to: number;
  offset: number;
  openStart: boolean;
  openEnd: boolean;
  tree: { topNode: SyntaxNode };
};
type Input = { read(from: number, to: number): string };
type MarkdownParser = typeof markdownLanguage.parser & {
  configure(ext: MarkdownExtension | (MarkdownExtension | typeof codeBlocks)[]): MarkdownParser;
};

/** Top-level blocks looked at, back from an edit, for a cut to resume reusing the old tree from. */
const CUT_LOOKBACK = 64;

/** Whether `input` holds two line breaks in `[from, to)`: the line starting at `from` and the next end there. */
function twoLinesWithin(input: Input, from: number, to: number): boolean {
  let breaks = 0;
  for (let pos = from; pos < to; pos += 4_096) {
    const chunk = input.read(pos, Math.min(pos + 4_096, to));
    for (let i = chunk.indexOf('\n'); i >= 0; i = chunk.indexOf('\n', i + 1)) if (++breaks === 2) return true;
  }
  return false;
}

/**
 * Whether `[from, to)` holds a blank line as `@lezer/markdown`'s `findBlankLine` sees one: a line
 * break, then only spaces, tabs or `>`, then a line break. Read backwards from `to`, where the
 * nearest one usually is.
 */
function blankLineWithin(input: Input, from: number, to: number): boolean {
  let inBlank = false;
  for (let pos = to; pos > from; ) {
    const start = Math.max(from, pos - 4_096);
    const chunk = input.read(start, pos);
    for (let i = chunk.length - 1; i >= 0; i--) {
      const c = chunk.charCodeAt(i);
      if (c === 10) {
        if (inBlank) return true;
        inBlank = true;
      } else if (c !== 32 && c !== 9 && c !== 13 && c !== 62) inBlank = false;
    }
    pos = start;
  }
  return false;
}

/** Whether `pos` starts a line of `input`. */
const lineStartAt = (input: Input, pos: number) => pos === 0 || input.read(pos - 1, pos) === '\n';

/**
 * The start of the last item of the top-level list `list` that may be a cut: an item right after
 * another of the same list, both at column 0 with one line break between, whose first line and the
 * next lie before the edit. The parser then reuses the items before the previous one (`takeNodes`
 * never stops right after a list item) and parses again from the previous item. What ended each
 * reused item, and what ends the previous one, is the first line of the item after it, read with at
 * most one line of lookahead: all of it lies before the edit, so a fresh parse ends them there too.
 * Nothing spans the boundary: a fence, an HTML block, a table or a nested list inside an item ends
 * with the item. `null` when there is no such item.
 */
function listCut(list: SyntaxNode, f: Fragment, input: Input): number | null {
  let item = list.childBefore(f.to + f.offset);
  for (let i = 0; item && i < CUT_LOOKBACK; i++, item = item.prevSibling) {
    const prev = item.prevSibling;
    if (!prev || item.name !== 'ListItem' || prev.name !== 'ListItem' || prev.from - f.offset <= f.from) return null;
    const start = item.from - f.offset;
    if (!lineStartAt(input, start) || !lineStartAt(input, prev.from - f.offset)) continue;
    if (!/^[ \t]*\n$/.test(input.read(prev.to - f.offset, start))) continue;
    if (twoLinesWithin(input, start, f.to)) return start;
  }
  return null;
}

/**
 * Where the parser may stop reusing a fragment of the old tree that ends at an edit: at the start
 * of the last cut paragraph before it (a top-level paragraph right after another, one line break
 * between), or of the last item of a top-level list that `listCut` accepts, when that line and the
 * next lie before the edit. Those two lines and the lines before decided the cut, so a fresh parse
 * cuts there too. Never inside a fenced code block (its end depends on every line after its start)
 * nor a table (a top-level one is a block of its own, never a cut). `null` when there is no such cut.
 */
function cutBefore(f: Fragment, input: Input): number | null {
  // A blank line after the cut: lezer already reuses up to it, which is further.
  const found = (start: number) => (blankLineWithin(input, start, f.to) ? null : start);
  let q = f.tree.topNode.childBefore(f.to + f.offset);
  for (let i = 0; q && i < CUT_LOOKBACK; i++, q = q.prevSibling) {
    if (q.to - f.offset <= f.from) return null;
    if (q.name === 'BulletList' || q.name === 'OrderedList') {
      const start = listCut(q, f, input);
      if (start !== null) return found(start);
    }
    const p = q.prevSibling;
    if (!p) return null;
    const start = q.from - f.offset;
    if (start <= f.from) return null;
    if (q.name !== 'Paragraph' || p.name !== 'Paragraph') continue;
    if (!/^[ \t]*\n[ \t]*$/.test(input.read(p.to - f.offset, start))) continue;
    if (!twoLinesWithin(input, start, f.to)) continue;
    return found(start);
  }
  return null;
}

// `codeBlocks`: the inside of a fenced block with a language is parsed by that language (#1177).
const extended = (markdownLanguage.parser as MarkdownParser).configure([longBlocks, codeBlocks]);
/**
 * `extended`, told that a fragment ending at an edit can be reused up to the last cut before the
 * edit. `@lezer/markdown` reuses such a fragment only up to its last blank line, as a paragraph
 * could go on past it: without blank lines, everything before the edit was parsed again on each
 * key (about 40 ms at 512 KB). A cut paragraph ends where its text says, so it cannot go on, and
 * so does a top-level list item followed by another (`listCut`).
 * A fragment whose edit lies in a top-level fenced code block first ends at the fence's start: no
 * node of the fence can be reused anyway (its end depends on every line after its start), and
 * `findBlankLine` would otherwise read the whole fence back from the edit on each key (3 ms at
 * 1 MiB). Nothing before the fence changed, so lezer's rules hold for the shorter fragment.
 *
 * Checked against `@lezer/markdown` 1.8.3 and `@lezer/common` 1.5.7 (pinned in package-lock.json).
 * It relies on behaviour they do not document: `FragmentCursor` reuses a fragment with `openEnd`
 * only up to `findBlankLine`, and one without up to its `to`, where `takeNodes` stops; parsing then
 * resumes at the next line as the start of a block. The incremental fuzz and the edit timings in
 * `note-editor-preview.test.ts` fail if an upgrade changes that.
 */
function makeCutAware(base: MarkdownParser): MarkdownParser {
  const parser: MarkdownParser = Object.create(base);
  parser.createParse = (input, fragments, ranges) =>
    base.createParse(
      input,
      fragments.flatMap((f) => {
        if (!f.openEnd) return [f];
        // `TreeFragment`, from `@lezer/common`, which the app does not depend on directly.
        const TreeFragment = f.constructor as new (...a: unknown[]) => typeof f;
        const q = f.tree.topNode.childBefore(f.to + f.offset);
        if (q?.name === 'FencedCode' && f.to + f.offset <= q.to) {
          if (q.from - f.offset <= f.from) return [];
          f = new TreeFragment(f.from, q.from - f.offset, f.tree, f.offset, f.openStart, true);
        }
        const end = cutBefore(f, input);
        return [end === null ? f : new TreeFragment(f.from, end, f.tree, f.offset, f.openStart, false)];
      }),
      ranges,
    );
  return parser;
}

const cutAware = makeCutAware(extended);

/** `markdownLanguage` with `longBlocks`: same language data, so the markdown commands still apply. */
export const noteMarkdown = new Language(markdownLanguage.data, cutAware, [], 'markdown');

/**
 * Same markdown language for the meeting notepad (#1100), without setext headings (`---` right
 * under a line stays a horizontal rule rather than turning the previous timestamped note into a
 * heading once empty lines are not stored).
 */
export const notepadMarkdown = new Language(
  markdownLanguage.data,
  makeCutAware((markdownLanguage.parser as MarkdownParser).configure([{ ...longBlocks, remove: ['SetextHeading'] }, codeBlocks])),
  [],
  'markdown',
);

/**
 * Parses the note to its end, a slice at a time while the page is idle. CodeMirror stops about
 * 100,000 characters past the visible part, and the tree it leaves can only be reused up to its
 * last blank line: without one, each key would parse everything again up to there. A complete
 * tree is reused around the edit, so keys stay cheap.
 */
export const parseToEnd = ViewPlugin.fromClass(
  class {
    private idle: number | null = null;
    private timer: ReturnType<typeof setTimeout> | null = null;

    constructor(readonly view: EditorView) {
      this.schedule();
    }

    update(u: ViewUpdate) {
      if (u.docChanged) this.schedule();
    }

    schedule() {
      if (this.idle !== null || this.timer !== null) return;
      if (typeof requestIdleCallback === 'function') this.idle = requestIdleCallback(this.step);
      else this.timer = setTimeout(this.step, PARSE_PAUSE_MS);
    }

    step = () => {
      this.idle = null;
      this.timer = null;
      const { state } = this.view;
      if (syntaxTreeAvailable(state, state.doc.length)) return;
      ensureSyntaxTree(state, state.doc.length, PARSE_SLICE_MS);
      this.schedule();
    };

    destroy() {
      if (this.idle !== null) cancelIdleCallback(this.idle);
      if (this.timer !== null) clearTimeout(this.timer);
    }
  },
);
