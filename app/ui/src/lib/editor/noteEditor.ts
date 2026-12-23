// CodeMirror 6 editor for the body of a note. The document is the markdown text itself:
// nothing is converted, rendering is done by the live preview's decorations (`livePreview.ts`);
// other modules add theirs through `extensions`.
import { EditorState, Transaction, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, WidgetType, keymap, tooltips, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { defaultKeymap, history, historyKeymap, indentLess, indentMore } from '@codemirror/commands';
import { Language, LanguageSupport } from '@codemirror/language';
import { markdownKeymap, pasteURLAsLink } from '@codemirror/lang-markdown';
import { indentListItem, outdentListItem, toggleTasks } from './format';
import { codeBlockView } from './codeBlocks';
import { livePreview } from './livePreview';
import { tablePreview } from './tablePreview';
import { noteMarkdown, parseToEnd } from './noteMarkdown';

export type NoteEditorOptions = {
  doc: string;
  label: string;
  placeholder: string;
  /** The text changed. It is not passed: serializing a large note at every key costs too much (read `state.doc` when needed). */
  onChange: () => void;
  /** Optional full view update listener (not called for silent programmatic replacements). */
  onUpdate?: (u: ViewUpdate) => void;
  onBlur: () => void;
  openLink: (url: string) => void;
  /** Markdown language variant (`noteMarkdown` by default). */
  language?: Language;
  /** Extra attributes on `.cm-content` (defaults to `data-memo-body`). */
  contentAttributes?: Record<string, string>;
  extensions?: Extension[];
};

/** Kept free between a tooltip and the edges of the content area. */
const TOOLTIP_INSET = 8;

/** The content area of the app, which the sidebar covers from outside; the page without one. */
const contentOf = (view: EditorView) => view.dom.closest('main') ?? view.dom.ownerDocument.documentElement;

/**
 * Keeps the menus and their filter bar inside the content area (#1344): the sidebar is drawn above
 * it, and would take the clicks of a menu reaching over it. CodeMirror places them in that space;
 * their widest, `--note-menu-room`, follows the area's size.
 */
const tooltipsInContent: Extension = [
  tooltips({
    tooltipSpace: (view) => {
      const { top, right, bottom, left } = contentOf(view).getBoundingClientRect();
      return { top: top + TOOLTIP_INSET, right: right - TOOLTIP_INSET, bottom: bottom - TOOLTIP_INSET, left: left + TOOLTIP_INSET };
    },
  }),
  ViewPlugin.define((view) => {
    if (typeof ResizeObserver !== 'function') return {};
    const observer = new ResizeObserver(([entry]) => {
      view.dom.style.setProperty('--note-menu-room', `${entry.contentRect.width - 2 * TOOLTIP_INSET}px`);
    });
    // Attached by then: the editor is created inside its parent.
    observer.observe(contentOf(view));
    return { destroy: () => observer.disconnect() };
  }),
];

const theme = EditorView.theme({
  '&': {
    color: 'var(--text)',
    backgroundColor: 'var(--surface)',
    fontSize: 'var(--fs-body)',
    height: '100%',
  },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'inherit', lineHeight: '1.6', overflow: 'auto' },
  // The side margin is a variable, so that a narrow panel can narrow it (`--note-pad-x`, MemoEditor).
  '.cm-content': { padding: '16px var(--note-pad-x, 28px) 32px', caretColor: 'var(--text)' },
  '.cm-line': { padding: '0' },
  '.cm-placeholder': { color: 'var(--text-3)' },
  '.cm-placeholder::before': { content: 'attr(data-placeholder)' },
  // The `/` menu (autocomplete tooltip), in the colors of the app's own menus.
  '.cm-tooltip': {
    backgroundColor: 'var(--surface)',
    color: 'var(--text)',
    border: '1px solid var(--line)',
    borderRadius: '10px',
    boxShadow: 'var(--shadow-md)',
    overflow: 'hidden',
    maxWidth: 'var(--note-menu-room, none)',
  },
  // CodeMirror's own selectors: a shorter one loses to its monospace font and tight rows.
  '.cm-tooltip.cm-tooltip-autocomplete > ul': {
    fontFamily: 'inherit',
    fontSize: 'var(--fs-body)',
    padding: '4px',
    // Eight rows (line height, row padding) and the list padding: CodeMirror's 10em shows five.
    maxHeight: 'calc(8 * (1.2em + 8px) + 8px)',
    // CodeMirror's own widths, within the content area (less the menu's borders).
    minWidth: 'min(250px, var(--note-menu-room, 250px))',
    maxWidth: 'min(700px, 95vw, var(--note-menu-room, 700px) - 2px)',
  },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': {
    color: 'var(--text)',
    padding: '4px 8px',
    borderRadius: '7px',
    // In a row so that a long title is cut before what follows it: the date and the lock.
    display: 'flex',
    alignItems: 'center',
  },
  // Only the title gives way; what follows it keeps its width.
  '.cm-tooltip-autocomplete > ul > li > *': { flexShrink: '0' },
  '.cm-tooltip-autocomplete > ul > li > .cm-completionLabel': {
    flexShrink: '1',
    minWidth: '0',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
  },
  '.cm-tooltip-autocomplete > ul > li[aria-selected]': {
    backgroundColor: 'var(--accent-soft-2)',
    color: 'var(--text)',
  },
  // The reference menu (`referenceMenu.ts`): kind icon, date and meeting or project, lock.
  '.cm-tooltip-autocomplete > ul > li > svg.cm-completionKind': {
    marginRight: '6px',
    color: 'var(--text-2)',
  },
  '.cm-tooltip-autocomplete .cm-completionDetail': {
    marginLeft: '8px',
    fontStyle: 'normal',
    fontSize: 'var(--fs-meta)',
    color: 'var(--text-2)',
  },
  // A long meeting or project name is cut; the date, at the start, never is.
  '.cm-tooltip-autocomplete > ul > li > .cm-completionDetail': {
    maxWidth: '22em',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
  },
  '.cm-completionLock': { marginLeft: '6px', color: 'var(--text-2)' },
  '.cm-completionLock svg': { verticalAlign: '-2px' },
  // Its filter bar, above the trigger.
  '.cm-reference-filter': { display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '2px', padding: '4px' },
  '.cm-reference-filter button': {
    font: 'inherit',
    fontSize: 'var(--fs-meta)',
    color: 'var(--text-2)',
    background: 'none',
    border: '0',
    borderRadius: '6px',
    padding: '2px 8px',
    cursor: 'pointer',
  },
  '.cm-reference-filter button:hover': { backgroundColor: 'var(--surface-2)' },
  '.cm-reference-filter button[aria-pressed="true"]': {
    backgroundColor: 'var(--accent-soft-2)',
    color: 'var(--text)',
  },
  '.cm-reference-filter-separator': {
    alignSelf: 'stretch',
    width: '1px',
    margin: '2px 4px',
    backgroundColor: 'var(--line)',
  },
});

/**
 * The empty note's placeholder, drawn by CSS (`::before`, from `data-placeholder`): no text node
 * inside the editable content. CodeMirror's own `placeholder()` puts its text in the line, and an
 * accessibility insertion (Voice Control, a text expander) on macOS made WebKit rewrite that line
 * with the placeholder's text in it, which CodeMirror then read back into the note.
 */
class PlaceholderWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: PlaceholderWidget): boolean {
    return other.text === this.text;
  }
  toDOM(): HTMLElement {
    const span = document.createElement('span');
    span.className = 'cm-placeholder';
    span.dataset.placeholder = this.text;
    span.setAttribute('aria-hidden', 'true');
    span.style.pointerEvents = 'none';
    return span;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

function notePlaceholder(text: string): Extension {
  const set = Decoration.set([Decoration.widget({ widget: new PlaceholderWidget(text), side: 1 }).range(0)]);
  const plugin = ViewPlugin.fromClass(
    class {
      constructor(readonly view: EditorView) {}
      get decorations(): DecorationSet {
        return this.view.state.doc.length ? Decoration.none : set;
      }
    },
    { decorations: (v) => v.decorations },
  );
  // Screen readers read the placeholder from the content's attribute.
  return [plugin, EditorView.contentAttributes.of({ 'aria-placeholder': text })];
}

// Set while `replaceDoc` runs, so the change it makes is not reported.
const silent = new WeakSet<EditorView>();

export function createNoteEditor(parent: HTMLElement, o: NoteEditorOptions): EditorView {
  const view: EditorView = new EditorView({
    parent,
    state: EditorState.create({
      doc: o.doc,
      extensions: [
        // Not `markdown()`: it pulls the HTML, CSS and JavaScript grammars into the bundle.
        new LanguageSupport(o.language ?? noteMarkdown, [pasteURLAsLink, parseToEnd]),
        history(),
        keymap.of([
          ...markdownKeymap,
          // A list item nests by its marker's width; any other line by the indent unit.
          { key: 'Tab', run: indentListItem },
          { key: 'Tab', run: indentMore },
          { key: 'Shift-Tab', run: outdentListItem },
          { key: 'Shift-Tab', run: indentLess },
          // Before the default Mod-Enter (a blank line), after the references' (opening one).
          { key: 'Mod-Enter', run: toggleTasks },
          ...defaultKeymap,
          ...historyKeymap,
        ]),
        EditorView.lineWrapping,
        notePlaceholder(o.placeholder),
        EditorView.contentAttributes.of({ 'aria-label': o.label, ...(o.contentAttributes ?? { 'data-memo-body': '' }) }),
        theme,
        tooltipsInContent,
        livePreview(o.openLink),
        tablePreview(),
        codeBlockView(),
        EditorView.updateListener.of((u) => {
          if (silent.has(u.view)) return;
          if (u.docChanged) o.onChange();
          o.onUpdate?.(u);
        }),
        EditorView.domEventHandlers({
          blur: () => {
            o.onBlur();
          },
        }),
        ...(o.extensions ?? []),
      ],
    }),
  });
  return view;
}

const isHigh = (c: number) => c >= 0xd800 && c <= 0xdbff;
const isLow = (c: number) => c >= 0xdc00 && c <= 0xdfff;

/**
 * The one change that turns `from` into `to`: what lies between their common start and their
 * common end, never splitting a surrogate pair. Linear in their length.
 */
export function minimalChange(from: string, to: string): { from: number; to: number; insert: string } | null {
  if (from === to) return null;
  const max = Math.min(from.length, to.length);
  let start = 0;
  while (start < max && from.charCodeAt(start) === to.charCodeAt(start)) start++;
  if (start > 0 && isHigh(from.charCodeAt(start - 1))) start--;
  let a = from.length;
  let b = to.length;
  while (a > start && b > start && from.charCodeAt(a - 1) === to.charCodeAt(b - 1)) {
    a--;
    b--;
  }
  if (a < from.length && isLow(from.charCodeAt(a))) {
    a++;
    b++;
  }
  return { from: start, to: a, insert: to.slice(start, b) };
}

/**
 * The changes that turn `from` into `to`, in the order of the text: [`minimalChange`], split by line
 * when it covers as many lines on both sides (a name replaced in several places), so the lines in
 * between, and a caret in them, are left alone. Linear in their length.
 */
export function minimalChanges(from: string, to: string): { from: number; to: number; insert: string }[] {
  const whole = minimalChange(from, to);
  if (!whole) return [];
  const old = from.slice(whole.from, whole.to).split('\n');
  const now = whole.insert.split('\n');
  if (old.length !== now.length) return [whole];
  const changes: { from: number; to: number; insert: string }[] = [];
  let at = whole.from;
  old.forEach((line, i) => {
    const c = minimalChange(line, now[i]);
    if (c) changes.push({ from: at + c.from, to: at + c.to, insert: c.insert });
    at += line.length + 1;
  });
  return changes;
}

/**
 * Shows `text` (a version saved elsewhere) without reporting it as typed and without an undo step
 * of its own: only what differs is changed ([`minimalChanges`]), so the caret and the selection stay
 * where they were in the text around them, and the user's own edits before it can still be undone
 * (each mapped through it, as CodeMirror does for a change made by someone else).
 */
export function replaceDoc(view: EditorView, text: string): void {
  const changes = minimalChanges(view.state.doc.toString(), text);
  if (changes.length === 0) return;
  silent.add(view);
  try {
    view.dispatch({ changes, annotations: Transaction.addToHistory.of(false) });
  } finally {
    silent.delete(view);
  }
}
