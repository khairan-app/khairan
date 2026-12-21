// Fenced code blocks of a note (#1177): a block whose info string names a language (```rust,
// ```ts, ```python…) is parsed by that language's grammar and coloured; a « Copier » button on its
// opening line copies its content. The grammars (`codeLanguages.ts`) are separate chunks of the
// bundle, each loaded the first time a note holds a block in that language, from the app itself
// (never from the network). Highlighting only reads the text: nothing in a block ever runs. The
// note's text is never changed, so exports keep the source as written.
import { HighlightStyle, LanguageDescription, ParseContext, languageDataProp, syntaxHighlighting, syntaxTree } from '@codemirror/language';
import { markdownLanguage } from '@codemirror/lang-markdown';
import type { EditorState, Extension, Range } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { parseMixed, type Parser, type SyntaxNode } from '@lezer/common';
import { tags, type Highlighter } from '@lezer/highlight';
import { t } from '../i18n.svelte';
import { copyText, toast } from '../ui.svelte';
import { codeLanguages } from './codeLanguages';

/**
 * Longest fenced block (in UTF-16 units, fences included) that gets a grammar: a longer one stays
 * in one colour, as before. Typing in a block parses all of it again, so this bounds the cost of a
 * key in a very large block (a pasted log marked ```json).
 */
export const MAX_COLOURED_BLOCK = 50_000;

/**
 * The language a block's info string names (`rust`, `ts`, `py`, `bash`…): its first word, in any
 * case. `null` for none or an unknown one.
 */
export function codeLanguage(info: string): LanguageDescription | null {
  const word = /^\S*/.exec(info.trim())?.[0] ?? '';
  return word ? LanguageDescription.matchLanguageName(codeLanguages, word, false) : null;
}

/**
 * The parser of a block's language. One not loaded yet starts loading, and the block stays plain
 * until it is there: CodeMirror then parses the note again (what `markdown({ codeLanguages })`
 * does).
 */
function codeParser(info: string): Parser | null {
  const lang = codeLanguage(info);
  if (!lang) return null;
  return lang.support ? lang.support.language.parser : ParseContext.getSkippingParser(lang.load());
}

/**
 * The `@lezer/markdown` extension that hands the inside of a fenced block with a language to that
 * language's parser, as `parseCode` does, for blocks up to `MAX_COLOURED_BLOCK` only. Indented
 * code blocks have no info string and stay plain; so do HTML blocks (no grammar for them here).
 */
export const codeBlocks = {
  wrap: parseMixed((node, input) => {
    if (node.name !== 'FencedCode' || node.to - node.from > MAX_COLOURED_BLOCK) return null;
    const info = node.node.getChild('CodeInfo');
    if (!info) return null;
    const parser = codeParser(input.read(info.from, info.to));
    return parser ? { parser, overlay: (n) => n.name === 'CodeText', bracketed: true } : null;
  }),
};

/**
 * Code colours, from the app's `--code-*` tokens (app.css, light and dark; 4.5:1 or more on the
 * code block in every theme, 7:1 in « Contraste élevé »: `code-colours-contrast.test.ts`).
 * Exported for that test.
 */
export const CODE_STYLES = [
  {
    tag: [tags.keyword, tags.controlKeyword, tags.definitionKeyword, tags.moduleKeyword, tags.operatorKeyword, tags.modifier, tags.self, tags.tagName, tags.deleted],
    color: 'var(--code-keyword)',
  },
  { tag: [tags.string, tags.special(tags.string), tags.regexp, tags.character, tags.escape, tags.url, tags.inserted], color: 'var(--code-string)' },
  { tag: [tags.number, tags.bool, tags.null, tags.atom, tags.constant(tags.name), tags.standard(tags.name)], color: 'var(--code-number)' },
  {
    tag: [tags.function(tags.variableName), tags.function(tags.propertyName), tags.function(tags.definition(tags.variableName)), tags.macroName],
    color: 'var(--code-function)',
  },
  { tag: [tags.typeName, tags.className, tags.namespace, tags.attributeName, tags.annotation, tags.meta], color: 'var(--code-type)' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment, tags.docComment], color: 'var(--code-comment)', fontStyle: 'italic' },
];

/** Exported for the tests, which look for its classes. */
export const codeStyle = HighlightStyle.define(CODE_STYLES);

/**
 * `codeStyle`, for the code inside blocks only: the note's own markdown keeps its look (an HTML
 * comment, a link title or an entity of the note is not coloured as code).
 */
const codeHighlighter: Highlighter = {
  style: (list) => codeStyle.style(list),
  scope: (type) => type.prop(languageDataProp) !== markdownLanguage.data,
};

/** A fence line (` ``` ` or `~~~`, with an info string or not), once its prefix is gone. */
const FENCE = /^ {0,3}(`{3,}|~{3,})/;

/**
 * The content of the fenced block `block` as its lines read, without its fences nor the prefix its
 * opening fence has (a list item's indent, a quote's `> `): what a reader would copy.
 */
export function blockContent(state: EditorState, block: { from: number; to: number }): string {
  const doc = state.doc;
  const open = doc.lineAt(block.from);
  const fenceAt = open.text.search(/`{3,}|~{3,}/);
  const prefix = Math.max(0, fenceAt);
  // Spaces and `>` up to the opening fence's column: a list item's indent, a quote's `> `.
  const strip = (text: string) => {
    let i = 0;
    while (i < prefix && i < text.length && (text[i] === ' ' || text[i] === '>')) i++;
    return text.slice(i);
  };
  const last = doc.lineAt(block.to);
  const closed = last.number > open.number && FENCE.test(strip(last.text));
  const lines: string[] = [];
  for (let n = open.number + 1; n <= (closed ? last.number - 1 : last.number); n++) lines.push(strip(doc.line(n).text));
  return lines.join('\n');
}

/** The fenced block whose opening line holds `pos`, or `null`. */
function blockAt(state: EditorState, pos: number): SyntaxNode | null {
  for (let n: SyntaxNode | null = syntaxTree(state).resolve(pos, 1); n; n = n.parent) if (n.name === 'FencedCode') return n;
  // The widget sits at the end of the opening line, which `resolve` may see past the node.
  for (let n: SyntaxNode | null = syntaxTree(state).resolve(pos, -1); n; n = n.parent) if (n.name === 'FencedCode') return n;
  return null;
}

async function copyBlock(view: EditorView, pos: number): Promise<void> {
  const block = blockAt(view.state, pos);
  if (!block) return;
  if (await copyText(blockContent(view.state, block))) toast(t('Code copié.'));
}

class CopyWidget extends WidgetType {
  constructor(
    readonly text: string,
    readonly label: string,
  ) {
    super();
  }
  eq(other: CopyWidget): boolean {
    return other.text === this.text && other.label === this.label;
  }
  toDOM(view: EditorView): HTMLElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'cm-code-copy';
    button.textContent = this.text;
    // Its visible text first (WCAG 2.5.3).
    button.setAttribute('aria-label', this.label);
    // Not a tab stop (the editor's content is the only one): the keyboard selects and copies.
    button.tabIndex = -1;
    // Keep the cursor where it is: the editor never sees the press.
    button.addEventListener('mousedown', (e) => e.preventDefault());
    button.addEventListener('click', (e) => {
      e.preventDefault();
      void copyBlock(view, view.posAtDOM(button));
    });
    return button;
  }
}

const headLine = Decoration.line({ class: 'cm-codeblock-head' });

/** Blocks that hold other blocks: a fence may sit inside them. */
const CONTAINERS = new Set(['Document', 'BulletList', 'OrderedList', 'ListItem', 'Blockquote']);

/**
 * A « Copier » button at the end of the opening line of each fenced block in `ranges` (the visible
 * part of the note). Pure, so it can be tested without a view.
 */
export function copyButtons(state: EditorState, ranges: readonly { from: number; to: number }[]): DecorationSet {
  const out: Range<Decoration>[] = [];
  const seen = new Set<number>();
  const tree = syntaxTree(state);
  // Read at each build, so a change of the interface language shows.
  const copyButton = Decoration.widget({ widget: new CopyWidget(t('Copier'), t('Copier le code')), side: 1 });
  for (const r of ranges)
    tree.iterate({
      from: r.from,
      to: r.to,
      enter: (n) => {
        if (n.name === 'FencedCode') {
          const open = state.doc.lineAt(n.from);
          if (open.from >= r.from && open.to <= r.to && !seen.has(open.from)) {
            seen.add(open.from);
            out.push(headLine.range(open.from), copyButton.range(open.to));
          }
          return false;
        }
        return CONTAINERS.has(n.name);
      },
    });
  return Decoration.set(out, true);
}

const copyPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = copyButtons(view.state, view.visibleRanges);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state))
        this.decorations = copyButtons(u.state, u.view.visibleRanges);
    }
  },
  { decorations: (p) => p.decorations },
);

const theme = EditorView.baseTheme({
  '.cm-codeblock-head': { position: 'relative' },
  '.cm-code-copy': {
    position: 'absolute',
    top: '2px',
    right: '6px',
    font: 'inherit',
    fontFamily: 'var(--font)',
    fontSize: 'var(--fs-micro)',
    lineHeight: '1.6',
    color: 'var(--text-2)',
    backgroundColor: 'var(--surface)',
    border: '1px solid var(--line-strong)',
    borderRadius: '6px',
    padding: '0 6px',
    cursor: 'pointer',
  },
  '.cm-code-copy:hover': { color: 'var(--text)' },
});

/** Colours inside code blocks, and their « Copier » buttons. */
export function codeBlockView(): Extension {
  const styles = codeStyle.module ? [EditorView.styleModule.of(codeStyle.module)] : [];
  return [syntaxHighlighting(codeHighlighter), ...styles, copyPlugin, theme];
}
