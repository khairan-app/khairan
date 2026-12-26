// Live preview for the note editor: markdown renders in place, and a line touched by the
// selection shows its raw text while the editor has focus. The document is never converted;
// everything here is decorations, built for the visible ranges only so a 1 MiB note stays
// responsive.
import { HighlightStyle, syntaxHighlighting, syntaxTree } from '@codemirror/language';
import { Facet, type EditorState, type Extension, type Range } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';
import { tags } from '@lezer/highlight';
import type { SyntaxNode } from '@lezer/common';
import { t } from '../i18n.svelte';
import { modKey } from '../platform';
import { plainLine, READ_CHARS } from '../plainLine';
import { actionBoxShown, actionBoxes, boxAction, tickBoxes } from './actionBoxes';
import { fileReferencesIn } from './attachments';
import { isEmbeddedExtractCard } from './extractEmbeds';
import { chipsIn, chipTheme, referenceChip, referencesChanged } from './references';

/**
 * Links that may open: what `openExternal` (`lib/api.ts`) lets through. Anything else does
 * nothing. `mailto:` waits for `openExternal` to accept it.
 */
export const SAFE_LINK = /^https?:\/\//i;

/**
 * The phone's choice: a box or a bullet stays drawn on the line being written too (no source to
 * read there: the bar above the keyboard changes the line), and what is ticked is struck through.
 */
export const listsStayDrawn = Facet.define<boolean, boolean>({ combine: (v) => v.includes(true) });

class BulletWidget extends WidgetType {
  eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const span = document.createElement('span');
    span.className = 'cm-bullet';
    span.textContent = '•';
    return span;
  }
}

class DividerWidget extends WidgetType {
  eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const hr = document.createElement('hr');
    hr.className = 'cm-divider';
    return hr;
  }
}

class CheckboxWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly label: string,
    /** The box is an action's status (#1097). */
    readonly action = false,
    /** Why it cannot be ticked: its action is gone. */
    readonly reason = '',
  ) {
    super();
  }
  eq(other: CheckboxWidget): boolean {
    return (
      other.checked === this.checked && other.label === this.label && other.action === this.action && other.reason === this.reason
    );
  }
  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.className = 'cm-task';
    box.checked = this.checked;
    box.setAttribute('aria-label', this.label);
    // Not a tab stop (the editor's content is the only one): the keyboard ticks it with Mod-Enter
    // on its line (`toggleTasks`).
    box.tabIndex = -1;
    box.setAttribute('aria-keyshortcuts', modKey === '⌘' ? 'Meta+Enter' : 'Control+Enter');
    box.title = t('Cocher ou décocher ({key})', { key: `${modKey}↵` });
    if (this.reason) {
      box.disabled = true;
      box.title = this.reason;
      box.setAttribute('aria-label', `${this.label} — ${this.reason}`);
      box.removeAttribute('aria-keyshortcuts');
    }
    // Keep the cursor where it is: the editor never sees the press.
    box.addEventListener('mousedown', (e) => e.preventDefault());
    // A click (or Space on the focused box) edits the text; the box redraws from it.
    box.addEventListener('click', (e) => {
      e.preventDefault();
      const at = view.posAtDOM(box) + 1;
      if (this.action) void tickBoxes(view, [{ at, checked: box.checked }]);
      else toggleTask(view, at - 1);
    });
    return box;
  }
}

// Flips the `[ ]` / `[x]` marker that starts at `pos`, as one undoable change.
function toggleTask(view: EditorView, pos: number): void {
  const marker = view.state.sliceDoc(pos, pos + 3);
  if (!/^\[[ xX]\]$/.test(marker)) return;
  view.dispatch({
    changes: { from: pos + 1, to: pos + 2, insert: marker[1] === ' ' ? 'x' : ' ' },
    userEvent: 'input.toggle',
  });
}

const bullet = Decoration.replace({ widget: new BulletWidget() });
const divider = Decoration.replace({ widget: new DividerWidget() });
const hidden = Decoration.replace({});
const taskDone = Decoration.mark({ class: 'cm-task-done' });
const dim = Decoration.mark({ class: 'cm-md-dim' });
const lineClass = new Map<string, Decoration>();
const line = (cls: string) => {
  let d = lineClass.get(cls);
  if (!d) lineClass.set(cls, (d = Decoration.line({ class: cls })));
  return d;
};

const INLINE_MARKS: Record<string, string> = {
  Emphasis: 'EmphasisMark',
  StrongEmphasis: 'EmphasisMark',
  Strikethrough: 'StrikethroughMark',
  InlineCode: 'CodeMark',
};

/** A link destination without the `<…>` that markdown allows around it. */
function linkTarget(raw: string): string {
  return raw.startsWith('<') && raw.endsWith('>') ? raw.slice(1, -1) : raw;
}

/** The last of the sorted, disjoint items that starts before `pos`, or `undefined`. */
function lastBefore<T extends { from: number }>(refs: readonly T[], pos: number): T | undefined {
  let lo = 0;
  let hi = refs.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (refs[mid].from < pos) lo = mid + 1;
    else hi = mid;
  }
  return refs[lo - 1];
}

/**
 * Builds the preview decorations for `ranges` only: the syntax tree is walked inside each range
 * and nothing outside them is decorated. Lines touched by the selection stay raw, but only while
 * the editor is `focused`. A `steno:` reference is the exception: it renders as a chip unless a
 * selection range overlaps its inside, whatever its line. Pure, so it can be tested without a view.
 */
export function previewDecorations(
  state: EditorState,
  ranges: readonly { from: number; to: number }[],
  focused = true,
): DecorationSet {
  const doc = state.doc;
  const tree = syntaxTree(state);
  // Lines touched by a selection range, as [first line start, last line end].
  const active = !focused
    ? []
    : state.selection.ranges.map((r) => ({
        from: doc.lineAt(r.from).from,
        to: doc.lineAt(r.to).to,
      }));
  const raw = (from: number, to: number) => active.some((a) => a.from <= to && a.to >= from);
  const drawn = state.facet(listsStayDrawn);
  // References, sorted and disjoint: the scanner decides where they are, not the syntax tree,
  // which reads `[a [b] c](…)` differently from the core.
  // The wikilinks that mean a note are among them.
  const refs = chipsIn(state, ranges);
  // Attached-file references (`steno:file/<id>`) are rendered by `attachments.ts`, not `livePreview`.
  const fileRefs = fileReferencesIn(state, ranges);
  const insideRef = (from: number, to: number) => {
    const r = lastBefore(refs, from + 1);
    if (r && to <= r.to) return true;
    const f = lastBefore(fileRefs, from + 1);
    return !!f && to <= f.to;
  };
  const overlapsRef = (from: number, to: number) => {
    const r = lastBefore(refs, to);
    if (r && r.to > from) return true;
    const f = lastBefore(fileRefs, to);
    return !!f && f.to > from;
  };
  const out: Range<Decoration>[] = [];
  // A node across two ranges is entered twice: decorate it once.
  const seen = new Set<string>();
  const add = (key: string, r: Range<Decoration>) => {
    if (seen.has(key)) return;
    seen.add(key);
    out.push(r);
  };
  const addLine = (pos: number, cls: string) => add(`l${pos}${cls}`, line(cls).range(pos));
  // Replace decorations from a plugin may not cross a line break.
  const replace = (from: number, to: number, deco = hidden) => {
    if (to > from && doc.lineAt(from).number === doc.lineAt(to).number)
      add(`r${from}`, deco.range(from, to));
  };
  const mark = (from: number, to: number, deco: Decoration) => {
    if (to > from) add(`m${from}:${to}`, deco.range(from, to));
  };
  const linesIn = (from: number, to: number, cls: string, within: { from: number; to: number }) => {
    const end = Math.min(to, within.to);
    for (let pos = Math.max(from, within.from); pos <= end; ) {
      const l = doc.lineAt(pos);
      addLine(l.from, cls);
      pos = l.to + 1;
    }
  };
  // The mark plus the space that follows it (`# `, `> `).
  const withSpace = (to: number) => (doc.sliceString(to, to + 1) === ' ' ? to + 1 : to);
  const spaceBefore = (from: number, floor: number) => {
    let at = from;
    while (at > floor && doc.sliceString(at - 1, at) === ' ') at--;
    return at;
  };

  for (const r of ranges) {
    tree.iterate({
      from: r.from,
      to: r.to,
      enter: (n) => {
        // A reference's own nodes (its link, the marks of its label) are the chip's business.
        if ((refs.length || fileRefs.length) && insideRef(n.from, n.to)) return false;
        const name = n.name;
        const heading = /^(ATX|Setext)Heading(\d)$/.exec(name);
        if (heading) {
          if (!raw(n.from, n.to)) addLine(doc.lineAt(n.from).from, `cm-h${heading[2]}`);
          return;
        }
        switch (name) {
          case 'HeaderMark': {
            const parent = n.node.parent;
            if (!parent || raw(parent.from, parent.to)) return;
            if (n.from === parent.from) replace(n.from, withSpace(n.to));
            else {
              // Closing `##`: hide it with the spaces before it, not past the opening mark.
              const first = parent.firstChild;
              const floor = first && first.name === 'HeaderMark' ? withSpace(first.to) : parent.from;
              replace(spaceBefore(n.from, Math.min(floor, n.from)), n.to);
            }
            return;
          }
          case 'EmphasisMark':
          case 'StrikethroughMark':
          case 'CodeMark': {
            const parent = n.node.parent;
            if (!parent) return;
            if (parent.name === 'FencedCode') mark(n.from, n.to, dim);
            else if (INLINE_MARKS[parent.name] === name && !raw(parent.from, parent.to))
              replace(n.from, n.to);
            return;
          }
          case 'CodeInfo':
            mark(n.from, n.to, dim);
            return;
          case 'Link':
            // A link around a reference stays as typed: it never opens, nor holds a chip.
            if (!raw(n.from, n.to) && !overlapsRef(n.from, n.to)) renderLink(n.node);
            return;
          case 'QuoteMark':
            if (!raw(n.from, n.to)) {
              addLine(doc.lineAt(n.from).from, 'cm-quote');
              replace(n.from, withSpace(n.to));
            }
            return;
          case 'ListMark':
            if (n.node.parent?.parent?.name !== 'BulletList' || (!drawn && raw(n.from, n.to))) return;
            // A task item shows its checkbox only: its `- ` goes, its indentation stays.
            if (n.node.nextSibling?.firstChild?.name === 'TaskMarker') replace(n.from, withSpace(n.to));
            else replace(n.from, n.to, bullet);
            return;
          case 'TaskMarker': {
            // An action's box stays on the caret's line too: the raw box could contradict it.
            const action = boxAction(state, refs, n.to);
            if (action || drawn || !raw(n.from, n.to)) {
              const checked = doc.sliceString(n.from + 1, n.from + 2) !== ' ';
              // Named after its task as read, without marks or addresses; a long line is read in part.
              const end = Math.min(doc.lineAt(n.from).to, n.to + 2 * READ_CHARS);
              const label = plainLine(doc.sliceString(n.to, end));
              const shown = action && actionBoxShown(state, action.ref, checked);
              const widget = shown
                ? new CheckboxWidget(shown.checked, label || t('Tâche'), true, shown.reason)
                : new CheckboxWidget(checked, label || t('Tâche'));
              replace(n.from, n.to, Decoration.replace({ widget, actionBox: !!action }));
              if (drawn && (shown ? shown.checked : checked)) mark(withSpace(n.to), doc.lineAt(n.from).to, taskDone);
            }
            return;
          }
          case 'HorizontalRule':
            if (!raw(n.from, n.to)) replace(n.from, n.to, divider);
            return;
          case 'FencedCode':
          case 'CodeBlock':
            linesIn(n.from, n.to, 'cm-codeblock', r);
            return;
          case 'Table':
            linesIn(n.from, n.to, 'cm-table', r);
            return;
          case 'TableDelimiter':
            mark(n.from, n.to, dim);
            return;
        }
      },
    });
  }

  // A chip per reference, except where a selection range overlaps its inside (an empty cursor
  // at its edge does not): there its raw text shows for editing. Standalone embedded extracts
  // rendered as block cards (`extractEmbeds.ts`) own their line and get no inline chip.
  const selected = focused ? state.selection.ranges : [];
  for (const r of refs) {
    if (r.embed && r.ref.kind === 'extract' && isEmbeddedExtractCard(state, doc.lineAt(r.from).from)) continue;
    if (!selected.some((s) => s.from < r.to && s.to > r.from))
      add(`c${r.from}`, referenceChip(state, r).range(r.from, r.to));
  }

  // `[label](url)` → only the label. A label whose URL may open is styled as a link and carries
  // the URL for the click handler; any other stays plain text.
  function renderLink(link: SyntaxNode) {
    const marks = link.getChildren('LinkMark');
    const urlNode = link.getChild('URL');
    if (marks.length < 3 || !urlNode || doc.sliceString(marks[1].to, marks[1].to + 1) !== '(') return;
    const [open, close] = marks;
    const url = linkTarget(doc.sliceString(urlNode.from, urlNode.to));
    replace(open.from, open.to);
    if (SAFE_LINK.test(url))
      mark(open.to, close.from, Decoration.mark({ class: 'cm-link', attributes: { 'data-url': url } }));
    replace(close.from, link.to);
  }

  return Decoration.set(out, true);
}

// Content styles that hold whether the line is raw or rendered.
const highlight = HighlightStyle.define([
  { tag: tags.heading, fontWeight: '650' },
  { tag: tags.heading1, fontSize: '1.5em' },
  { tag: tags.heading2, fontSize: '1.3em' },
  { tag: tags.heading3, fontSize: '1.15em' },
  { tag: tags.emphasis, fontStyle: 'italic' },
  { tag: tags.strong, fontWeight: '650' },
  { tag: tags.strikethrough, textDecoration: 'line-through' },
  { tag: tags.monospace, fontFamily: 'var(--mono)', fontSize: 'max(var(--fs-micro), 0.92em)' },
  { tag: tags.processingInstruction, color: 'var(--text-3)' },
  { tag: [tags.url, tags.labelName], color: 'var(--text-3)' },
  { tag: tags.quote, color: 'var(--text-2)' },
]);

const theme = EditorView.baseTheme({
  '.cm-link': {
    color: 'var(--accent-text)',
    textDecoration: 'underline',
    textDecorationColor: 'var(--accent-line)',
    cursor: 'pointer',
  },
  '.cm-quote': { borderLeft: '3px solid var(--line-strong)', paddingLeft: '12px !important' },
  '.cm-bullet': { color: 'var(--text-3)' },
  '.cm-task': { margin: '0 4px 0 0', verticalAlign: 'middle', cursor: 'pointer' },
  '.cm-divider': {
    display: 'inline-block',
    width: '100%',
    border: 'none',
    borderTop: '1px solid var(--line-strong)',
    margin: '0',
    verticalAlign: 'middle',
  },
  '.cm-codeblock': {
    fontFamily: 'var(--mono)',
    fontSize: 'max(var(--fs-micro), 0.92em)',
    backgroundColor: 'var(--surface-2)',
  },
  // A block's fences and language name: `--text-3` does not reach 4.5:1 on the block's background.
  '.cm-codeblock .cm-md-dim, .cm-codeblock .cm-md-dim *': { color: 'var(--text-2)' },
  '.cm-table': { fontFamily: 'var(--mono)', fontSize: 'max(var(--fs-micro), 0.92em)' },
  '.cm-md-dim': { color: 'var(--text-3)' },
});

/**
 * The live preview: decorations over the visible ranges, link clicks, task checkboxes, reference
 * chips. Without `references()` (`references.ts`), a chip shows its typed label.
 */
export function livePreview(openLink: (url: string) => void): Extension {
  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = previewDecorations(view.state, view.visibleRanges, view.hasFocus);
      }
      update(u: ViewUpdate) {
        if (
          u.docChanged ||
          u.selectionSet ||
          u.viewportChanged ||
          u.focusChanged ||
          referencesChanged(u) ||
          syntaxTree(u.startState) !== syntaxTree(u.state)
        )
          this.decorations = previewDecorations(u.state, u.view.visibleRanges, u.view.hasFocus);
      }
    },
    {
      decorations: (p) => p.decorations,
      // The caret never goes into an action's box, which hides its characters on its line too.
      provide: (p) =>
        EditorView.atomicRanges.of(
          (view) => view.plugin(p)?.decorations.update({ filter: (_from, _to, d) => !!d.spec.actionBox }) ?? Decoration.none,
        ),
      eventHandlers: {
        // On press, before the cursor moves into the line and shows it raw. The webview never
        // navigates: the label is a span, not an anchor.
        mousedown(e) {
          if (
            e.button !== 0 ||
            !(e.target instanceof Element) ||
            e.target.closest('.cm-ref, .cm-file-chip, .cm-file-block, .cm-extract-card')
          )
            return false;
          const url = e.target.closest('.cm-link')?.getAttribute('data-url');
          if (url == null || !SAFE_LINK.test(url)) return false;
          e.preventDefault();
          openLink(url);
          return true;
        },
      },
    },
  );
  return [plugin, actionBoxes(), syntaxHighlighting(highlight), theme, chipTheme];
}
