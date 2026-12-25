// Tables of the live preview: a Markdown table (GFM) whose lines are not being edited shows as a
// real table. A view plugin cannot replace whole lines with a block widget, so this is a state
// field. It walks the top-level blocks only (a table nested in a quote or a list stays as typed),
// and a widget is rebuilt only when its table's text changes: typing elsewhere redraws nothing.
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, Prec, StateEffect, StateField, type EditorState, type Extension, type Range, type Transaction } from '@codemirror/state';
import { Decoration, EditorView, keymap, WidgetType, type DecorationSet } from '@codemirror/view';
import type { SyntaxNode, Tree } from '@lezer/common';

/** A table of the document: where it is, its text and its node. */
export type TableBlock = { from: number; to: number; text: string; node: SyntaxNode };

type Align = 'left' | 'center' | 'right' | null;

/** Top-level tables, in order. Only the document's direct children are visited. */
export function findTables(state: EditorState, tree: Tree = syntaxTree(state)): TableBlock[] {
  const out: TableBlock[] = [];
  const c = tree.cursor();
  if (!c.firstChild()) return out;
  do {
    if (c.name === 'Table') out.push({ from: c.from, to: c.to, text: state.doc.sliceString(c.from, c.to), node: c.node });
  } while (c.nextSibling());
  return out;
}

function alignments(delimiterRow: string): Align[] {
  return delimiterRow
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((cell) => {
      const s = cell.trim();
      const left = s.startsWith(':');
      const right = s.endsWith(':');
      return left && right ? 'center' : right ? 'right' : left ? 'left' : null;
    });
}

const INLINE_TAGS: Record<string, string> = {
  StrongEmphasis: 'strong',
  Emphasis: 'em',
  InlineCode: 'code',
  Strikethrough: 's',
};

/** Renders the inline content of `node` (a cell) into `into`: marks go, their content stays. */
function renderInline(node: SyntaxNode, text: string, base: number, into: HTMLElement): void {
  let pos = node.from;
  const gap = (to: number) => {
    if (to > pos) into.append(text.slice(pos - base, to - base));
  };
  for (let child = node.firstChild; child; child = child.nextSibling) {
    gap(child.from);
    pos = child.to;
    const name = child.name;
    if (name.endsWith('Mark') || name === 'URL' || name === 'LinkTitle' || name === 'LinkLabel') continue;
    if (name === 'Escape') {
      into.append(text.slice(child.from + 1 - base, child.to - base));
      continue;
    }
    const tag = INLINE_TAGS[name];
    if (tag) {
      const el = document.createElement(tag);
      renderInline(child, text, base, el);
      into.append(el);
    } else if (name === 'Link' || name === 'Image') {
      // The label only: a table never opens a link, a click edits the cell.
      renderInline(child, text, base, into);
    } else {
      into.append(text.slice(child.from - base, child.to - base));
    }
  }
  gap(node.to);
}

/** A cell of a row: its node (none when empty) and where its text starts, from the table's start. */
type Cell = { node: SyntaxNode | null; offset: number };

/**
 * The cells of a row, one per place between pipes: an empty cell has no node, so the pipes say
 * where each cell is. The place after the last pipe is a cell only when it holds text.
 */
export function rowCells(row: SyntaxNode, base: number): Cell[] {
  const cells: Cell[] = [];
  let open: Cell | null = null;
  for (let c = row.firstChild; c; c = c.nextSibling) {
    if (c.name === 'TableDelimiter') {
      if (open) cells.push(open);
      open = { node: null, offset: c.to - base };
    } else if (c.name === 'TableCell') {
      // A cell with text: the cursor goes to the start of its text.
      open = { node: c, offset: c.from - base };
    }
  }
  if (open?.node) cells.push(open);
  return cells;
}

export class TableWidget extends WidgetType {
  constructor(
    readonly text: string,
    readonly table: SyntaxNode,
    readonly from: number,
  ) {
    super();
  }

  eq(other: TableWidget): boolean {
    return other.text === this.text;
  }

  toDOM(view: EditorView): HTMLElement {
    const wrap = document.createElement('div');
    wrap.className = 'cm-table-widget';
    const table = document.createElement('table');
    wrap.append(table);
    const rows: { header: boolean; cells: Cell[] }[] = [];
    let align: Align[] = [];
    for (let row = this.table.firstChild; row; row = row.nextSibling) {
      if (row.name === 'TableDelimiter') {
        align = alignments(this.text.slice(row.from - this.from, row.to - this.from));
        continue;
      }
      if (row.name !== 'TableHeader' && row.name !== 'TableRow') continue;
      rows.push({ header: row.name === 'TableHeader', cells: rowCells(row, this.from) });
    }
    const columns = Math.max(align.length, ...rows.map((r) => r.cells.length));
    const head = document.createElement('thead');
    const body = document.createElement('tbody');
    for (const r of rows) {
      const tr = document.createElement('tr');
      for (let i = 0; i < columns; i++) {
        const cell = r.cells[i];
        const td = document.createElement(r.header ? 'th' : 'td');
        if (align[i]) td.style.textAlign = align[i]!;
        if (cell?.node) renderInline(cell.node, this.text, this.from, td);
        td.dataset.offset = String(cell ? cell.offset : (r.cells.at(-1)?.offset ?? 0));
        tr.append(td);
      }
      (r.header ? head : body).append(tr);
    }
    table.append(head, body);
    // A press in a cell puts the cursor in that cell, which shows the table's Markdown.
    wrap.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const cell = (e.target as Element).closest?.('th, td') as HTMLElement | null;
      const start = view.posAtDOM(wrap);
      const offset = cell ? Number(cell.dataset.offset) : 0;
      view.dispatch({ selection: { anchor: Math.min(start + offset, view.state.doc.length) } });
      view.focus();
    });
    return wrap;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

const setFocus = StateEffect.define<boolean>();

type TablesState = { tables: TableBlock[]; focused: boolean; decorations: DecorationSet };

/** Tables touched by a selection range (its edges included) stay as typed, while focused. */
function decorate(state: EditorState, tables: TableBlock[], focused: boolean): DecorationSet {
  if (!tables.length) return Decoration.none;
  const ranges = focused ? state.selection.ranges : [];
  const out: Range<Decoration>[] = [];
  for (const t of tables) {
    if (ranges.some((r) => r.from <= t.to && r.to >= t.from)) continue;
    out.push(Decoration.replace({ widget: new TableWidget(t.text, t.node, t.from), block: true }).range(t.from, t.to));
  }
  return Decoration.set(out);
}

function sameTables(a: TableBlock[], b: TableBlock[]): boolean {
  return a.length === b.length && a.every((t, i) => t.from === b[i].from && t.to === b[i].to && t.text === b[i].text);
}

function next(value: TablesState, tr: Transaction): TablesState {
  let focused = value.focused;
  for (const e of tr.effects) if (e.is(setFocus)) focused = e.value;
  const treeChanged = syntaxTree(tr.startState) !== syntaxTree(tr.state);
  const found = tr.docChanged || treeChanged ? findTables(tr.state) : value.tables;
  const tables = sameTables(found, value.tables) ? value.tables : found;
  if (tables === value.tables && focused === value.focused && !tr.selection && !tr.docChanged) return value;
  return { tables, focused, decorations: decorate(tr.state, tables, focused) };
}

export const tableField = StateField.define<TablesState>({
  create(state) {
    const tables = findTables(state);
    return { tables, focused: false, decorations: decorate(state, tables, false) };
  },
  update: next,
  provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
});

const theme = EditorView.baseTheme({
  '.cm-table-widget': { overflowX: 'auto', padding: '4px 0', cursor: 'text' },
  '.cm-table-widget table': { borderCollapse: 'collapse', fontSize: 'max(var(--fs-micro), 0.95em)' },
  '.cm-table-widget th, .cm-table-widget td': {
    border: '1px solid var(--line-strong)',
    padding: '4px 10px',
    verticalAlign: 'top',
    minWidth: '3em',
  },
  '.cm-table-widget th': { backgroundColor: 'var(--surface-2)', fontWeight: '600', textAlign: 'left' },
  '.cm-table-widget code': { fontFamily: 'var(--mono)', fontSize: 'max(var(--fs-micro), 0.92em)' },
});

/**
 * Up or Down that would jump over a drawn table enters it instead: the cursor goes to its last
 * line (Up) or its first (Down), at the same column, and the table shows its Markdown.
 */
function enterTable(forward: boolean) {
  return (view: EditorView): boolean => {
    const main = view.state.selection.main;
    if (!main.empty) return false;
    const { tables } = view.state.field(tableField);
    if (!tables.length) return false;
    const moved = view.moveVertically(main, forward).head;
    const head = main.head;
    const crossed = tables.find((t) => (forward ? t.from > head && t.from <= moved : t.to < head && t.to >= moved));
    if (!crossed) return false;
    const doc = view.state.doc;
    const column = head - doc.lineAt(head).from;
    const line = doc.lineAt(forward ? crossed.from : crossed.to);
    view.dispatch({ selection: EditorSelection.cursor(line.from + Math.min(column, line.length)), scrollIntoView: true });
    return true;
  };
}

/** Renders the note's top-level tables; their Markdown shows while the selection touches them. */
export function tablePreview(): Extension {
  return [
    tableField,
    EditorView.focusChangeEffect.of((_state, focusing) => setFocus.of(focusing)),
    Prec.high(keymap.of([
      { key: 'ArrowUp', run: enterTable(false) },
      { key: 'ArrowDown', run: enterTable(true) },
    ])),
    theme,
  ];
}
