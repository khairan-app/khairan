// Fenced code blocks in the note editor (#1177): a block naming a language is parsed by it and
// coloured once its grammar has loaded, the others stay as they were, the note's own markdown keeps
// its look, and « Copier » copies the block's content as a reader sees it.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ensureSyntaxTree, languageDataProp, syntaxTree } from '@codemirror/language';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { EditorState } from '@codemirror/state';
import type { SyntaxNode, Tree } from '@lezer/common';
import type { EditorView } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { MAX_COLOURED_BLOCK, blockContent, codeLanguage, codeStyle, copyButtons } from '../editor/codeBlocks';
import { codeLanguages } from '../editor/codeLanguages';
import { createNoteEditor } from '../editor/noteEditor';
import { noteMarkdown } from '../editor/noteMarkdown';
import { toasts } from '../ui.svelte';

let view: EditorView | undefined;

function make(doc: string) {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: 'Écrire…',
    onChange: () => {},
    onBlur: () => {},
    openLink: () => {},
  });
  return view;
}

afterEach(() => {
  view?.destroy();
  view = undefined;
  document.body.innerHTML = '';
  vi.restoreAllMocks();
});

const state = (doc: string) => EditorState.create({ doc, extensions: [noteMarkdown] });

/** The whole note's tree (`syntaxTree(state)` keeps the tree the state was created with). */
const fullTree = (doc: string) => ensureSyntaxTree(state(doc), doc.length, 5_000)!;

/** The name of the language whose tree holds `pos` (resolving into nested trees), `null` for the note's markdown. */
function languageAt(tree: Tree, pos: number): string | null {
  for (let n: SyntaxNode | null = tree.resolveInner(pos, 1); n; n = n.parent) {
    const data = n.type.isTop ? n.type.prop(languageDataProp) : undefined;
    if (data) return data === markdownLanguage.data ? null : n.type.name;
  }
  return null;
}

const keywordClass = codeStyle.style([tags.keyword])!;
const commentClass = codeStyle.style([tags.comment])!;

describe('code block languages', () => {
  it('reads the language from the first word of the info string, in any case', () => {
    expect(codeLanguage('rust')?.name).toBe('Rust');
    expect(codeLanguage('RS')?.name).toBe('Rust');
    expect(codeLanguage('rust ignore')?.name).toBe('Rust');
    expect(codeLanguage('ts')?.name).toBe('TypeScript');
    expect(codeLanguage('py')?.name).toBe('Python');
    expect(codeLanguage('bash')?.name).toBe('Shell');
    expect(codeLanguage('json')?.name).toBe('JSON');
    expect(codeLanguage('sql')?.name).toBe('SQL');
    expect(codeLanguage('c++')?.name).toBe('C++');
  });

  it('knows no language for an empty or unknown info string', () => {
    expect(codeLanguage('')).toBeNull();
    expect(codeLanguage('   ')).toBeNull();
    expect(codeLanguage('klingon')).toBeNull();
    // A word containing a language name is not that language.
    expect(codeLanguage('rustique')).toBeNull();
  });

  it('gives each spelling to one language only', () => {
    const all = codeLanguages.flatMap((l) => [...new Set(l.alias)]);
    expect(all.filter((a, i) => all.indexOf(a) !== i)).toEqual([]);
    expect(all.filter((a) => a !== a.toLowerCase())).toEqual([]);
  });

  it('loads every language it names', async () => {
    for (const l of codeLanguages) await expect(l.load(), l.name).resolves.toBeTruthy();
  });

  it('parses a block in a loaded language with that language, and nothing else', async () => {
    await codeLanguage('rust')!.load();
    const doc = '```rust\nfn main() {}\n```\n\n```\nfn plain() {}\n```\n\n```klingon\nfn other() {}\n```\n\n    fn indented() {}\n\nfn text() {}';
    const tree = fullTree(doc);
    expect(languageAt(tree, doc.indexOf('main'))).not.toBeNull();
    expect(languageAt(tree, doc.indexOf('plain'))).toBeNull();
    expect(languageAt(tree, doc.indexOf('other'))).toBeNull();
    expect(languageAt(tree, doc.indexOf('indented'))).toBeNull();
    expect(languageAt(tree, doc.indexOf('text'))).toBeNull();
  });

  // TypeScript: a Lezer grammar parses all of a block, where a legacy mode (Rust) stops past the
  // visible part, which a state without a view sets to its first 3,000 characters.
  it(`leaves a block longer than ${MAX_COLOURED_BLOCK} units in one colour`, async () => {
    await codeLanguage('ts')!.load();
    const long = `\`\`\`ts\n${'let x = 1;\n'.repeat(Math.ceil(MAX_COLOURED_BLOCK / 11))}\`\`\``;
    const short = '```ts\nlet y = 2;\n```';
    const doc = `${long}\n\n${short}`;
    const tree = fullTree(doc);
    expect(languageAt(tree, doc.indexOf('let x'))).toBeNull();
    expect(languageAt(tree, doc.indexOf('let y'))).not.toBeNull();
  });

  it('colours a block once its language has loaded, in the editor', async () => {
    const doc = '```python\ndef semis():  # le matin\n    pass\n```';
    const v = make(doc);
    await vi.waitFor(() => {
      const kw = [...v.contentDOM.querySelectorAll(`.${keywordClass}`)].map((e) => e.textContent);
      expect(kw).toContain('def');
    });
    expect([...v.contentDOM.querySelectorAll(`.${commentClass}`)].map((e) => e.textContent)).toEqual(['# le matin']);
    // The text itself is untouched: exports keep the source as written.
    expect(v.state.doc.toString()).toBe(doc);
  });

  it("keeps the note's own markdown out of the code colours", async () => {
    const doc = '<!-- une remarque -->\n\nUn [lien](https://exemple.org "titre") &amp; du texte.\n\n```python\n# commentaire\n```';
    const v = make(doc);
    await vi.waitFor(() => expect(v.contentDOM.querySelectorAll(`.${commentClass}`)).toHaveLength(1));
    expect(v.contentDOM.querySelector(`.${commentClass}`)?.textContent).toBe('# commentaire');
  });
});

describe('copying a code block', () => {
  const contentOf = (doc: string) => {
    const s = state(doc);
    ensureSyntaxTree(s, doc.length, 5_000);
    let block: { from: number; to: number } | null = null;
    syntaxTree(s).iterate({
      enter: (n) => {
        if (n.name === 'FencedCode' && !block) block = { from: n.from, to: n.to };
      },
    });
    return blockContent(s, block!);
  };

  it('copies the lines between the fences', () => {
    expect(contentOf('Avant\n\n```rust\nfn main() {\n    semer();\n}\n```\n\nAprès')).toBe('fn main() {\n    semer();\n}');
    expect(contentOf('~~~\nune ligne\n~~~')).toBe('une ligne');
    expect(contentOf('```\n```')).toBe('');
  });

  it("copies to the end of the note when the block is not closed", () => {
    expect(contentOf('```sh\nls\npwd')).toBe('ls\npwd');
  });

  it("leaves out a list item's indent and a quote's marks", () => {
    expect(contentOf('- étape\n  ```sh\n  ls -l\n    cd bac\n  ```')).toBe('ls -l\n  cd bac');
    expect(contentOf('> ```\n> une ligne\n>   en retrait\n> ```')).toBe('une ligne\n  en retrait');
  });

  it('puts one button on the opening line of each fenced block in range, none on indented code', () => {
    const doc = 'Texte\n\n```rust\nfn a() {}\n```\n\n    indenté\n\n- ```\n  b\n  ```';
    const s = state(doc);
    ensureSyntaxTree(s, doc.length, 5_000);
    const widgets = (ranges: { from: number; to: number }[]) => {
      const at: number[] = [];
      copyButtons(s, ranges).between(0, doc.length, (from, to, d) => {
        if (d.spec.widget) at.push(from);
      });
      return at;
    };
    expect(widgets([{ from: 0, to: doc.length }])).toEqual([doc.indexOf('```rust') + 7, doc.indexOf('- ```') + 5]);
    // Only the visible part counts.
    expect(widgets([{ from: 0, to: 5 }])).toEqual([]);
  });

  it('copies the block from its button, and says so', async () => {
    const write = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
    const v = make('```rust\nfn main() {}\n```\n\nAprès');
    // The editor stops parsing after 20 ms and goes on when idle: on a busy computer the button
    // comes a moment after the text.
    const button = await vi.waitFor(() => {
      const found = v.contentDOM.querySelector<HTMLButtonElement>('.cm-code-copy');
      expect(found).not.toBeNull();
      return found!;
    });
    expect(button.getAttribute('aria-label')).toBe('Copier le code');
    expect(button.textContent).toBe('Copier');
    button.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith('fn main() {}'));
    await vi.waitFor(() => expect(toasts.list.map((t) => t.text)).toContain('Code copié.'));
    expect(v.state.doc.toString()).toBe('```rust\nfn main() {}\n```\n\nAprès');
  });
});
