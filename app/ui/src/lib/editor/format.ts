// Formatting commands for the note editor: pure state commands (no view needed) plus the
// keymap that binds them. The document stays markdown text; these only edit that text.
import { EditorSelection, type ChangeSpec, type EditorState, type Transaction } from '@codemirror/state';
import type { KeyBinding } from '@codemirror/view';
import { t } from '../i18n.svelte';
import { CODE, insideNode } from './syntax';

export type StateCommand = (target: {
  state: EditorState;
  dispatch: (tr: Transaction) => void;
}) => boolean;

export type Mark = 'bold' | 'italic' | 'strike' | 'code';
export type Block = 'paragraph' | 'h1' | 'h2' | 'h3' | 'bullet' | 'ordered' | 'task' | 'quote';

const MARKERS: Record<Mark, string> = { bold: '**', italic: '*', strike: '~~', code: '`' };

// Number of consecutive `ch` characters going away from `pos` (backwards or forwards).
function runLength(state: EditorState, pos: number, ch: string, dir: -1 | 1): number {
  const doc = state.doc;
  let n = 0;
  while (true) {
    const at = dir < 0 ? pos - n - 1 : pos + n;
    if (at < 0 || at >= doc.length || doc.sliceString(at, at + 1) !== ch) return n;
    n++;
  }
}

// Whether the mark is on, given the runs of its character on each side of the text. Bold and
// italic share `*`: a run of 1 or 3 includes italic, 2 or 3 includes bold.
function isOn(mark: Mark, left: number, right: number): boolean {
  const n = Math.min(left, right);
  if (mark === 'italic') return n % 2 === 1;
  if (mark === 'code') return n >= 1;
  return n >= 2;
}

type Change = { from: number; to: number; insert?: string };

/**
 * Wraps the selection in the mark's markers, or removes them when it is already wrapped. A
 * selection over several lines is handled line by line (markdown does not span line breaks);
 * empty lines are skipped.
 */
export function toggleMark(mark: Mark): StateCommand {
  const m = MARKERS[mark];
  const ch = m[0];
  const len = m.length;
  return ({ state, dispatch }) => {
    dispatch(
      state.update(
        state.changeByRange((range) => {
          if (range.empty) {
            return {
              changes: { from: range.from, insert: m + m },
              range: EditorSelection.cursor(range.from + len),
            };
          }
          const doc = state.doc;
          const changes: Change[] = [];
          for (let n = doc.lineAt(range.from).number; n <= doc.lineAt(range.to).number; n++) {
            const line = doc.line(n);
            const a = Math.max(line.from, range.from);
            const b = Math.min(line.to, range.to);
            if (doc.sliceString(a, b).trim() === '') continue;
            const outer = isOn(mark, runLength(state, a, ch, -1), runLength(state, b, ch, 1));
            const text = doc.sliceString(a, b);
            const inner =
              !outer &&
              text.length >= 2 * len &&
              isOn(mark, runLength(state, a, ch, 1), runLength(state, b, ch, -1));
            if (outer) {
              changes.push({ from: a - len, to: a }, { from: b, to: b + len });
            } else if (inner) {
              changes.push({ from: a, to: a + len }, { from: b - len, to: b });
            } else {
              changes.push({ from: a, to: a, insert: m }, { from: b, to: b, insert: m });
            }
          }
          if (changes.length === 0) return { range };
          const delta = (pos: number, strict: boolean) =>
            changes
              .filter((c) => (strict ? c.from < pos : c.to <= pos))
              .reduce((sum, c) => sum + (c.insert?.length ?? 0) - (c.to - c.from), 0);
          return {
            changes,
            range: EditorSelection.range(
              range.from + delta(range.from, false),
              range.to + delta(range.to, true),
            ),
          };
        }),
        { userEvent: 'input.format', scrollIntoView: true },
      ),
    );
    return true;
  };
}

/** `[selection](https://)` with the address selected; `[](https://)` with the cursor in `[]`. */
export const insertLink: StateCommand = ({ state, dispatch }) => {
  dispatch(
    state.update(
      state.changeByRange((range) => {
        const text = state.doc.sliceString(range.from, range.to);
        const url = 'https://';
        const insert = `[${text}](${url})`;
        if (range.empty) {
          return {
            changes: { from: range.from, insert },
            range: EditorSelection.cursor(range.from + 1),
          };
        }
        const start = range.from + text.length + 3;
        return {
          changes: { from: range.from, to: range.to, insert },
          range: EditorSelection.range(start, start + url.length),
        };
      }),
      { userEvent: 'input.format', scrollIntoView: true },
    ),
  );
  return true;
};

const PREFIX = /^(\s*)(#{1,6} |[-*+] \[[ xX]\] |[-*+] |\d+[.)] |> )?/;

function kindOf(prefix: string | undefined): Block {
  if (!prefix) return 'paragraph';
  if (prefix.startsWith('#')) {
    const n = prefix.length - 1;
    return n === 1 ? 'h1' : n === 2 ? 'h2' : n === 3 ? 'h3' : 'paragraph';
  }
  if (prefix.startsWith('>')) return 'quote';
  if (/^[-*+] \[/.test(prefix)) return 'task';
  if (/^\d/.test(prefix)) return 'ordered';
  return 'bullet';
}

function prefixFor(kind: Block, index: number): string {
  switch (kind) {
    case 'h1':
      return '# ';
    case 'h2':
      return '## ';
    case 'h3':
      return '### ';
    case 'bullet':
      return '- ';
    case 'ordered':
      return `${index + 1}. `;
    case 'task':
      return '- [ ] ';
    case 'quote':
      return '> ';
    default:
      return '';
  }
}

/**
 * Sets the block kind of every selected line; applying the line's own kind clears it. The cursor
 * keeps its place in the line's text: inside the old prefix or at either end of it (an empty line,
 * for one), it goes after the new prefix, so typing goes on after the marker. In the indentation
 * before the prefix, it stays where it is.
 */
export function setBlock(kind: Block): StateCommand {
  return ({ state, dispatch }) => {
    const doc = state.doc;
    const { from, to } = state.selection.main;
    const first = doc.lineAt(from).number;
    // A triple-click selects the line and its line break: `to` is then the next line's start.
    const last = doc.lineAt(to > from && doc.lineAt(to).from === to ? to - 1 : to).number;
    const lines = [];
    for (let n = first; n <= last; n++) lines.push(doc.line(n));
    const same = lines.every((l) => kindOf(PREFIX.exec(l.text)?.[2]) === kind);
    const target: Block = same ? 'paragraph' : kind;
    const changes = lines.map((l, i) => {
      const match = PREFIX.exec(l.text);
      const indent = match?.[1] ?? '';
      const oldPrefix = match?.[2] ?? '';
      return {
        from: l.from + indent.length,
        to: l.from + indent.length + oldPrefix.length,
        insert: prefixFor(target, i),
      };
    });
    const set = state.changes(changes);
    // A position inside or at either end of a replaced prefix lands after the new one; any other
    // position just follows the text. CodeMirror's default mapping would leave a cursor sitting
    // where the prefix is inserted before it.
    const map = (pos: number) => {
      const c = changes.find((ch) => ch.from <= pos && pos <= ch.to);
      return c ? set.mapPos(c.to, 1) : set.mapPos(pos, 1);
    };
    const selection = EditorSelection.create(
      state.selection.ranges.map((r) => EditorSelection.range(map(r.anchor), map(r.head))),
      state.selection.mainIndex,
    );
    dispatch(state.update({ changes: set, selection, userEvent: 'input.format', scrollIntoView: true }));
    return true;
  };
}

// Inserts `text` on the current line when it is empty, otherwise on a new line after it.
// `cursor` is the offset inside `text` where the cursor goes. With `blankBefore`, a blank line
// separates it from a line of text above it.
function insertBlock(text: string, cursor: number, blankBefore = false): StateCommand {
  return ({ state, dispatch }) => {
    const doc = state.doc;
    const line = doc.lineAt(state.selection.main.head);
    const empty = line.text.trim() === '';
    // The line the block lands under: this one when it holds text, else the one before it.
    const above = !empty ? line : line.number > 1 ? doc.line(line.number - 1) : null;
    const lead = (empty ? '' : '\n') + (blankBefore && above && above.text.trim() !== '' ? '\n' : '');
    const from = empty ? line.from : line.to;
    dispatch(
      state.update({
        changes: { from, to: line.to, insert: lead + text },
        selection: EditorSelection.cursor(from + lead.length + cursor),
        userEvent: 'input.format',
        scrollIntoView: true,
      }),
    );
    return true;
  };
}

export const insertCodeBlock: StateCommand = (target) => insertBlock('```\n\n```', 4)(target);

export const insertTable: StateCommand = (target) => {
  const col = t('Colonne');
  const header = `| ${col} | ${col} |`;
  const separator = '| --- | --- |';
  const body = '|  |  |';
  const newlines = 2;
  const insideFirstCell = 2; // after "| "
  const cursor = header.length + separator.length + newlines + insideFirstCell;
  return insertBlock(`${header}\n${separator}\n${body}`, cursor)(target);
};

// A blank line above the rule: right under a line of text, `---` makes that line a heading.
export const insertDivider: StateCommand = (target) => insertBlock('---', 3, true)(target);

/** How much of a line the list commands read: its indentation and its list marker. */
const LINE_HEAD = 64;
/** Lines read above the cursor to find the item a list item nests under or comes back to. */
const LOOK_BACK = 200;
/** A list item: its indentation, its marker (`-`, `*`, `+`, `1.`, `1)`) and the spaces after it. */
const LIST_ITEM = /^( *)([-*+]|\d{1,9}[.)])( +|$)/;
/** A task item's box, after any quote marks and its list marker: `[ ]` or `[x]`. */
const TASK = /^((?: {0,3}> ?)*\s*(?:[-*+]|\d{1,9}[.)]) +)\[([ xX])\](?=\s|$)/;

type Line = { from: number; to: number; number: number };

const lineHead = (state: EditorState, l: Line) => state.sliceDoc(l.from, Math.min(l.to, l.from + LINE_HEAD));

/**
 * A list item's indentation and the width of its marker with the space after it (`- ` is 2,
 * `1. ` 3, `10. ` 4): what a line needs in front of it to nest under that item. Five spaces or
 * more after the marker are an indented code block, so the marker's content starts after one.
 */
function listItem(head: string): { indent: number; width: number } | null {
  const m = LIST_ITEM.exec(head);
  if (!m) return null;
  const spaces = m[3].length === 0 || m[3].length > 4 ? 1 : m[3].length;
  return { indent: m[1].length, width: m[2].length + spaces };
}

/** The lines the main selection touches (a triple-click's trailing line break is not one). */
function selectedLines(state: EditorState): Line[] {
  const doc = state.doc;
  const { from, to } = state.selection.main;
  const first = doc.lineAt(from).number;
  const last = doc.lineAt(to > from && doc.lineAt(to).from === to ? to - 1 : to).number;
  const out: Line[] = [];
  for (let n = first; n <= last; n++) out.push(doc.line(n));
  return out;
}

/**
 * The item `item` (on line `number`) nests under, or comes back out of: going up, the nearest list
 * item at the same indentation (`sibling`) or at a smaller one (`parent`). Reads `LOOK_BACK` lines
 * at most, and only the start of each.
 */
function neighbour(state: EditorState, number: number, item: { indent: number }, want: 'sibling' | 'parent') {
  for (let n = number - 1; n >= Math.max(1, number - LOOK_BACK); n--) {
    const prev = listItem(lineHead(state, state.doc.line(n)));
    if (!prev) continue;
    if (prev.indent < item.indent) return want === 'parent' ? prev : null;
    if (prev.indent === item.indent && want === 'sibling') return prev;
  }
  return null;
}

function shiftLines(state: EditorState, dispatch: (tr: Transaction) => void, lines: Line[], delta: number): void {
  const changes = lines.flatMap((l): ChangeSpec[] => {
    const head = lineHead(state, l);
    if (delta > 0) return head.trim() === '' && l.to - l.from <= LINE_HEAD ? [] : [{ from: l.from, insert: ' '.repeat(delta) }];
    const spaces = /^ */.exec(head)?.[0].length ?? 0;
    return spaces ? [{ from: l.from, to: l.from + Math.min(spaces, -delta) }] : [];
  });
  const set = state.changes(changes);
  dispatch(
    state.update({ changes: set, selection: state.selection.map(set, 1), userEvent: delta > 0 ? 'input.indent' : 'delete.dedent' }),
  );
}

/**
 * Tab on a list item: nests it, and the other selected lines with it, under the item above it at
 * the same indentation, by that item's marker width (3 under `1. `, 4 under `10. `), which is what
 * Markdown needs to read it as nested; the first item of a list moves by its own marker's width.
 * `false` on a line that is not a list item, so Tab indents it as usual.
 */
export const indentListItem: StateCommand = ({ state, dispatch }) => {
  const lines = selectedLines(state);
  const item = listItem(lineHead(state, lines[0]));
  if (!item) return false;
  const sibling = neighbour(state, lines[0].number, item, 'sibling');
  shiftLines(state, dispatch, lines, (sibling ?? item).width);
  return true;
};

/**
 * Shift-Tab on a nested list item: brings it, and the other selected lines with it, back to the
 * indentation of the item it is nested under, undoing `indentListItem`. `false` when there is no
 * such item above it, so Shift-Tab unindents as usual.
 */
export const outdentListItem: StateCommand = ({ state, dispatch }) => {
  const lines = selectedLines(state);
  const item = listItem(lineHead(state, lines[0]));
  if (!item || item.indent === 0) return false;
  const parent = neighbour(state, lines[0].number, item, 'parent');
  if (!parent) return false;
  shiftLines(state, dispatch, lines, parent.indent - item.indent);
  return true;
};

/** A task box of the text: where its character is, and whether it is ticked. */
export type TaskBox = { at: number; checked: boolean };

/** The task boxes of the selected lines; boxes in code are text. */
export function selectedBoxes(state: EditorState): TaskBox[] {
  const boxes: TaskBox[] = [];
  for (const l of selectedLines(state)) {
    const m = TASK.exec(lineHead(state, l));
    if (!m) continue;
    const at = l.from + m[1].length + 1;
    if (!insideNode(state, at, CODE)) boxes.push({ at, checked: m[2] !== ' ' });
  }
  return boxes;
}

/**
 * Ticks or unticks the task boxes (`- [ ]`, `- [x]`) of the selected lines, in one undoable change:
 * the keyboard's way to the boxes the live preview draws. Several boxes are all ticked when one of
 * them is not, else all unticked. Boxes in code are text. `false` when no selected line has a box.
 */
export const toggleTasks: StateCommand = ({ state, dispatch }) => {
  const boxes = selectedBoxes(state);
  if (boxes.length === 0) return false;
  const tick = boxes.some((b) => !b.checked) ? 'x' : ' ';
  dispatch(
    state.update({
      changes: boxes.map((b) => ({ from: b.at, to: b.at + 1, insert: tick })),
      userEvent: 'input.toggle',
    }),
  );
  return true;
};

export const formatKeymap: KeyBinding[] = [
  { key: 'Mod-b', run: toggleMark('bold') },
  { key: 'Mod-i', run: toggleMark('italic') },
  { key: 'Mod-e', run: toggleMark('code') },
  { key: 'Mod-k', run: insertLink },
];
