import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { undo } from '@codemirror/commands';
import { ensureSyntaxTree, Language, syntaxTree, syntaxTreeAvailable } from '@codemirror/language';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { EditorState } from '@codemirror/state';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { createNoteEditor } from '../editor/noteEditor';
import { LONG_BLOCK, SPLIT_MAX_LINES, noteMarkdown, parseToEnd, startsBlock } from '../editor/noteMarkdown';
import { listsStayDrawn, previewDecorations, SAFE_LINK } from '../editor/livePreview';

let view: EditorView | undefined;

// CodeMirror reports a focus change 10 ms after the DOM event.
const settle = () => new Promise((r) => setTimeout(r, 20));

async function focus(v: EditorView) {
  v.focus();
  await settle();
  expect(v.hasFocus).toBe(true);
}

// A focused editor with the cursor at `cursor`: the cursor line is raw.
async function make(doc: string, cursor: number, openLink: (url: string) => void = () => {}) {
  const v = makeUnfocused(doc, cursor, openLink);
  await focus(v);
  return v;
}

function makeUnfocused(doc: string, cursor: number, openLink: (url: string) => void = () => {}) {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: 'Écrire…',
    onChange: () => {},
    onBlur: () => {},
    openLink,
  });
  view.dispatch({ selection: { anchor: cursor } });
  return view;
}

/**
 * Best time of each job over `runs` turns, the two measured one after the other in alternating
 * order. A pause of the machine slows one run of one job; a real slowdown slows every run.
 */
function bestOfEach(a: () => void, b: () => void, runs = 15): [number, number] {
  const best = [Infinity, Infinity];
  for (let i = 0; i < runs; i++) {
    for (const k of i % 2 ? [1, 0] : [0, 1]) {
      const start = performance.now();
      (k ? b : a)();
      best[k] = Math.min(best[k], performance.now() - start);
    }
  }
  return [best[0], best[1]];
}

/** `noteMarkdown` counting the characters its parses read (`read()`), from the last `reset()`. */
function countingMarkdown() {
  let read = 0;
  const parser = noteMarkdown.parser;
  const counting = Object.create(parser) as typeof parser;
  counting.createParse = (input, fragments, ranges) =>
    parser.createParse(
      {
        get length() {
          return input.length;
        },
        lineChunks: input.lineChunks,
        chunk(from) {
          const text = input.chunk(from);
          read += text.length;
          return text;
        },
        read(from, to) {
          read += to - from;
          return input.read(from, to);
        },
      },
      fragments,
      ranges,
    );
  return { language: new Language(noteMarkdown.data, counting, [], 'markdown'), read: () => read, reset: () => void (read = 0) };
}

const lines = (v: EditorView) => [...v.contentDOM.querySelectorAll<HTMLElement>('.cm-line')];

function mousedown(el: Element) {
  el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
}

afterEach(() => {
  view?.destroy();
  view = undefined;
  document.body.innerHTML = '';
});

describe('live preview', () => {
  it('hides heading marks off the cursor line and shows them on it', async () => {
    const doc = '# Titre\n\nTexte';
    const v = await make(doc, doc.length);
    expect(lines(v)[0].textContent).toBe('Titre');
    expect(lines(v)[0].classList.contains('cm-h1')).toBe(true);

    v.dispatch({ selection: { anchor: 3 } });
    expect(lines(v)[0].textContent).toBe('# Titre');
    expect(lines(v)[0].classList.contains('cm-h1')).toBe(false);
  });

  it('renders a link label only, and raw text when the cursor is in it', async () => {
    const doc = 'Voir [site](https://exemple.org)\n\nfin';
    const v = await make(doc, doc.length);
    expect(lines(v)[0].textContent).toBe('Voir site');
    expect(v.contentDOM.querySelector('.cm-link')?.textContent).toBe('site');

    v.dispatch({ selection: { anchor: 7 } });
    expect(lines(v)[0].textContent).toBe('Voir [site](https://exemple.org)');
    expect(v.contentDOM.querySelector('.cm-link')).toBeNull();
  });

  it('builds decorations only inside the given ranges', () => {
    let state = EditorState.create({
      doc: Array.from({ length: 2000 }, () => '**x**').join('\n'),
      extensions: [markdown({ base: markdownLanguage })],
    });
    ensureSyntaxTree(state, state.doc.length, 10_000);
    state = state.update({}).state;
    expect(syntaxTree(state).length).toBe(state.doc.length);

    const end10 = state.doc.line(10).to;
    const late = { from: state.doc.line(1500).from, to: state.doc.line(1505).to };
    const starts: number[] = [];
    previewDecorations(state, [{ from: 0, to: end10 }, late]).between(0, state.doc.length, (from) => {
      starts.push(from);
    });
    expect(starts.length).toBeGreaterThan(0);
    expect(starts.every((s) => s <= end10 || (s >= late.from && s <= late.to))).toBe(true);
    expect(starts.some((s) => s >= late.from)).toBe(true);
  });

  it('toggles a task when its checkbox is clicked', async () => {
    const doc = '- [ ] a\n\nfin';
    const v = await make(doc, doc.length);
    const box = v.contentDOM.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(box).not.toBeNull();
    expect(box?.getAttribute('aria-label')).toBe('a');
    expect(box?.checked).toBe(false);

    mousedown(box as HTMLInputElement);
    box?.click();
    expect(v.state.doc.toString()).toBe('- [x] a\n\nfin');
    expect(v.state.selection.main.head).toBe(doc.length);
    expect(v.contentDOM.querySelector<HTMLInputElement>('input[type="checkbox"]')?.checked).toBe(true);

    undo(v);
    expect(v.state.doc.toString()).toBe('- [ ] a\n\nfin');
  });

  it('opens https links only (what `openExternal` lets through)', async () => {
    expect(SAFE_LINK.test('https://exemple.org')).toBe(true);
    expect(SAFE_LINK.test('http://exemple.org')).toBe(true);
    expect(SAFE_LINK.test('http:exemple.org')).toBe(false);
    expect(SAFE_LINK.test('mailto:alice@exemple.org')).toBe(false);
    expect(SAFE_LINK.test('javascript:alert(1)')).toBe(false);

    const openLink = vi.fn();
    const safe = '[x](https://exemple.org)\n\nfin';
    let v = await make(safe, safe.length, openLink);
    mousedown(v.contentDOM.querySelector('.cm-link') as Element);
    expect(openLink).toHaveBeenCalledWith('https://exemple.org');
    v.destroy();

    openLink.mockClear();
    const unsafe = '[x](javascript:alert(1))\n\nfin';
    v = await make(unsafe, unsafe.length, openLink);
    // Rendered as plain text: not styled as a link, and a press on it opens nothing.
    expect(lines(v)[0].textContent).toBe('x');
    expect(v.contentDOM.querySelector('.cm-link')).toBeNull();
    mousedown(lines(v)[0].querySelector('span') ?? lines(v)[0]);
    expect(openLink).not.toHaveBeenCalled();
  });

  it('names a checkbox after its task, or "Tâche" when it has none', async () => {
    const doc = '- [ ] relire\n- [x] \n\nfin';
    const v = await make(doc, doc.length);
    const names = [...v.contentDOM.querySelectorAll('input[type="checkbox"]')].map((b) => b.getAttribute('aria-label'));
    expect(names).toEqual(['relire', 'Tâche']);
  });

  it('names a checkbox after its task as read, without marks nor addresses, and says how to tick it', async () => {
    const doc = '- [x] relire **vite** [Budget *Cygne*](steno:note/4) et [la doc](https://exemple.org)\n\nfin';
    const v = await make(doc, doc.length);
    const box = v.contentDOM.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(box?.getAttribute('aria-label')).toBe('relire vite Budget Cygne et la doc');
    expect(box?.checked).toBe(true);
    expect(box?.tabIndex).toBe(-1);
    expect(box?.getAttribute('aria-keyshortcuts')).toMatch(/^(Meta|Control)\+Enter$/);
    // A 1 MiB task line is named from its start.
    const long = `- [ ] ${'a'.repeat(1 << 20)}`;
    const state = EditorState.create({ doc: long, extensions: [noteMarkdown] });
    ensureSyntaxTree(state, 100);
    const slice = vi.spyOn(state, 'sliceDoc');
    const spy = vi.spyOn(state.doc, 'sliceString');
    previewDecorations(state, [{ from: 0, to: 100 }], false);
    const read = [...slice.mock.calls, ...spy.mock.calls].map(([a = 0, b = long.length]) => b - a);
    expect(Math.max(0, ...read)).toBeLessThan(20_000);
  });

  it('ticks and unticks the box of the cursor line with Mod-Enter, one undo step each', async () => {
    const doc = '- [ ] relire\n\nfin';
    const v = await make(doc, 4);
    // CodeMirror's Mod follows `navigator.platform` (jsdom's is not a Mac's).
    const mac = /Mac/.test(navigator.platform);
    const modEnter = () =>
      runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'Enter', metaKey: mac, ctrlKey: !mac }), 'editor');
    expect(modEnter()).toBe(true);
    expect(v.state.doc.toString()).toBe('- [x] relire\n\nfin');
    expect(modEnter()).toBe(true);
    expect(v.state.doc.toString()).toBe(doc);
    undo(v);
    expect(v.state.doc.toString()).toBe('- [x] relire\n\nfin');
    // Elsewhere, Mod-Enter keeps its default: a new line below.
    v.dispatch({ selection: { anchor: doc.length } });
    modEnter();
    expect(v.state.doc.toString()).toBe('- [x] relire\n\nfin\n');
  });

  it('Tab nests a numbered item, Shift-Tab brings it back', async () => {
    const doc = '1. a\n2. b';
    const v = await make(doc, doc.length);
    const key = (key: string, shiftKey = false) => runScopeHandlers(v, new KeyboardEvent('keydown', { key, shiftKey }), 'editor');
    expect(key('Tab')).toBe(true);
    expect(v.state.doc.toString()).toBe('1. a\n   2. b');
    expect(key('Tab', true)).toBe(true);
    expect(v.state.doc.toString()).toBe(doc);
    // Any other line: the indent unit, as before.
    v.dispatch({ changes: { from: 0, insert: 'texte\n\n' }, selection: { anchor: 2 } });
    key('Tab');
    expect(v.state.doc.toString().startsWith('  texte')).toBe(true);
  });

  it('strips the angle brackets around a link destination', async () => {
    const openLink = vi.fn();
    const doc = '[x](<https://a.org>)\n\nfin';
    const v = await make(doc, doc.length, openLink);
    const link = v.contentDOM.querySelector('.cm-link');
    expect(link?.getAttribute('data-url')).toBe('https://a.org');
    mousedown(link as Element);
    expect(openLink).toHaveBeenCalledWith('https://a.org');
  });

  it('hides closing heading marks without passing the opening one', async () => {
    const doc = '## Titre ##\n# #\n\nfin';
    const v = await make(doc, doc.length);
    expect(lines(v)[0].textContent).toBe('Titre');
    expect(lines(v)[0].classList.contains('cm-h2')).toBe(true);
    expect(lines(v)[1].textContent).toBe('');
    expect(lines(v)[1].classList.contains('cm-h1')).toBe(true);
  });

  it('keeps the box and the bullet of the line being written when the page asks for it (the phone), and strikes what is done', async () => {
    const doc = '- [x] fait\n- [ ] à faire\n- point\n**gras**';
    const parent = document.createElement('div');
    document.body.appendChild(parent);
    view = createNoteEditor(parent, { doc, label: 'x', placeholder: '', onChange: () => {}, onBlur: () => {}, openLink: () => {}, extensions: [listsStayDrawn.of(true)] });
    view.dispatch({ selection: { anchor: 0, head: doc.length } });
    await focus(view);
    expect(view.contentDOM.querySelectorAll('input[type="checkbox"]')).toHaveLength(2);
    expect(view.contentDOM.querySelectorAll('.cm-bullet')).toHaveLength(1);
    expect([...view.contentDOM.querySelectorAll('.cm-task-done')].map((e) => e.textContent)).toEqual(['fait']);
    // The rest of the line stays as typed while it is written.
    expect(lines(view)[3].textContent).toBe('**gras**');
  });

  it('shows a task item as its checkbox only, a bullet item with its bullet', async () => {
    const doc = '- [ ] a\n- b\n\nfin';
    const v = await make(doc, doc.length);
    expect(lines(v)[0].querySelector('input[type="checkbox"]')).not.toBeNull();
    expect(lines(v)[0].querySelector('.cm-bullet')).toBeNull();
    expect(lines(v)[0].textContent).toBe(' a'); // checkbox, then the text's own space
    expect(lines(v)[1].querySelector('.cm-bullet')).not.toBeNull();
    expect(lines(v)[1].textContent).toBe('• b');
  });

  it('renders every line while the editor is not focused', async () => {
    const v = makeUnfocused('# Titre\n\nTexte', 3);
    expect(v.hasFocus).toBe(false);
    expect(lines(v)[0].textContent).toBe('Titre');

    await focus(v);
    expect(lines(v)[0].textContent).toBe('# Titre');
  });

  it('renders --- as a divider widget', async () => {
    const doc = 'a\n\n---\n\nb';
    const v = await make(doc, 0);
    expect(lines(v)[2].querySelector('hr')).not.toBeNull();
    expect(lines(v)[2].textContent).toBe('');

    v.dispatch({ selection: { anchor: 4 } });
    expect(lines(v)[2].querySelector('hr')).toBeNull();
    expect(lines(v)[2].textContent).toBe('---');
  });

  it('decorating a 3 KB range of a 1 MiB document costs about what it costs in a 64 KiB one', () => {
    // A made-up journal: headings, lists, tasks, links and references, repeated up to the size.
    // Only the range is read, so its cost does not grow with the document. Compared with a 64 KiB
    // one rather than a fixed time, which a slow CI runner (Windows) went past.
    const block = [
      '## Atelier du jeudi',
      '',
      'Notes **importantes** sur le *jardin partagé*, avec un [plan](https://exemple.test/plan).',
      '- arroser les tomates',
      '- [ ] commander du terreau',
      '- [x] réparer la brouette',
      'Voir [Réunion de quartier](steno:meeting/m7) et [Liste](steno:note/12).',
      '> Une citation `en code` pour finir.',
      '',
    ].join('\n');
    const decorate = (bytes: number, at: number) => {
      const parts: string[] = [];
      for (let size = 0; size < bytes; size += block.length + 1) parts.push(block);
      let state = EditorState.create({ doc: parts.join('\n'), extensions: [markdown({ base: markdownLanguage })] });
      expect(state.doc.length).toBeGreaterThanOrEqual(bytes);
      ensureSyntaxTree(state, at + 3_000, 10_000);
      state = state.update({}).state;
      return () => void previewDecorations(state, [{ from: at, to: at + 3_000 }]);
    };
    const [small, big] = bestOfEach(decorate(64 * 1024, 30_000), decorate(1024 * 1024, 500_000));
    expect(big, `1 MiB ${big} ms, 64 KiB ${small} ms`).toBeLessThanOrEqual(2 * small + 1);
  }, 30_000);

  it('parses a long paragraph in blocks and leaves the tail of a very long line plain', () => {
    const nodes = (doc: string, name: string) => {
      const state = EditorState.create({ doc, extensions: [noteMarkdown] });
      const tree = ensureSyntaxTree(state, doc.length, 10_000);
      expect(tree).not.toBeNull();
      const found: { from: number; to: number }[] = [];
      tree!.iterate({ enter: (n) => void (n.name === name && found.push({ from: n.from, to: n.to })) });
      return found;
    };
    // 2,000 lines without a blank one: one paragraph for CommonMark, cut in blocks here.
    const lines = Array.from({ length: 2_000 }, (_, i) => `Relevé ${i} du carnet, avec du **gras** au milieu.`);
    const many = lines.join('\n');
    const paragraphs = nodes(many, 'Paragraph');
    expect(paragraphs.length).toBeGreaterThan(20);
    const linesOf = (p: { from: number; to: number }) => many.slice(p.from, p.to).split('\n').length;
    expect(Math.max(...paragraphs.map(linesOf))).toBeLessThanOrEqual(SPLIT_MAX_LINES);
    expect(nodes(many, 'StrongEmphasis')).toHaveLength(lines.length);
    // A block ends where a line says so: a line break typed in the first block leaves the others.
    const broken = many.replace('Relevé 3 du', 'Relevé 3\n du');
    expect(nodes(broken, 'Paragraph').slice(-10)).toEqual(paragraphs.slice(-10).map((p) => ({ from: p.from + 1, to: p.to + 1 })));
    // A short paragraph and a long table are untouched: one block each.
    expect(nodes('un\ndeux\ntrois', 'Paragraph')).toEqual([{ from: 0, to: 13 }]);
    const table = ['| Jour | Tâche |', '| --- | --- |', ...Array.from({ length: 300 }, (_, i) => `| ${i} | arroser le bac ${i} |`)].join('\n');
    expect(nodes(table, 'Table')).toEqual([{ from: 0, to: table.length }]);
    // One line: markup is read on its first LONG_BLOCK units only.
    const one = '**début** ' + 'x'.repeat(LONG_BLOCK) + ' **fin**';
    expect(nodes(one, 'StrongEmphasis')).toEqual([{ from: 0, to: 9 }]);
  });

  it('never cuts a paragraph where the line would start another block: same blocks as stock markdown', () => {
    // Every node but paragraphs (a cut adds paragraphs, nothing else), as [name, from, to].
    const blocks = (doc: string, lang: typeof noteMarkdown) => {
      const state = EditorState.create({ doc, extensions: [lang] });
      const out: string[] = [];
      ensureSyntaxTree(state, doc.length, 10_000)!.iterate({
        enter: (n) => void (n.name !== 'Paragraph' && out.push(`${n.name}@${n.from}-${n.to}`)),
      });
      return out;
    };
    const same = (doc: string) => expect(blocks(doc, noteMarkdown), doc.slice(-60)).toEqual(blocks(doc, markdownLanguage));
    const x17 = Array.from({ length: 17 }, () => 'x').join('\n');
    // Each of these lines would end the paragraph by its hash alone (`startsBlock`).
    const after = (line: string, rest = '') => {
      expect(startsBlock(line), line).toBe(true);
      same(`${x17}\n${line}${rest}`);
    };
    after('<span data-n="6">', '\nUn **gras** et un [lien](https://exemple.org).');
    after('<u title="t4">', '\nUn **gras** à la suite.');
    for (const n of [28, 31]) after('='.repeat(n));
    after('-'.repeat(26));
    after('53. Point suivant');
    after('[note35]: https://exemple.org');
    after('- Point 9');
    // Nor before a line that makes it a heading or a table's header.
    const x16 = Array.from({ length: 16 }, () => 'x').join('\n');
    for (const [line, next] of [
      ['Ligne 5 du carnet', '================'],
      ['Ligne 14 du carnet', '----------------'],
      ['Ligne 16 | colonne', '--- | ---'],
    ]) {
      expect(startsBlock(line), line).toBe(true);
      same(`${x16}\n${line}\n${next}\nUn **gras**`);
    }
    // At the 1,000-line cap too: lines that never start a block by themselves.
    const filler = ['aa', 'ab', 'ac', 'ad', 'ae', 'af', 'ag', 'ah'].find((l) => !startsBlock(l))!;
    const capped = Array.from({ length: SPLIT_MAX_LINES }, () => filler).join('\n');
    same(`${capped}\n</u>\nUn **gras** et un [lien](https://exemple.org).`);
    same(`${capped}\n6. Point suivant`);
    // Tables, with and without outer pipes, at the top and in a quote, of rows that cut a paragraph.
    const tasks = ['arroser', 'tailler', 'pailler', 'semer', 'récolter', 'désherber', 'rempoter'];
    const rows = Array.from({ length: 300 }, (_, i) => `${i} | ${tasks[(i * 5) % 7]} le bac ${(i * 37) % 101}`);
    expect(blocks(rows.join('\n'), noteMarkdown)).toEqual([`Document@0-${rows.join('\n').length}`]);
    // Several rows would end a paragraph by their hash alone: only the table and pipe rules keep them.
    expect(rows.filter((r) => startsBlock(r)).length).toBeGreaterThan(3);
    for (const quote of ['', '> '])
      for (const pipe of [false, true]) {
        const row = (r: string) => quote + (pipe ? `| ${r} |` : r);
        same([row('Jour | Tâche'), row('--- | ---'), ...rows.map(row)].join('\n'));
      }
    // A table may interrupt a paragraph whose first line has no pipe: no cut at a line with one.
    expect(startsBlock('note 74 | détail')).toBe(true);
    same([x16, 'note 74 | détail', 'suite', 'Jour | Tâche', '--- | ---', ...rows.slice(0, 20)].join('\n'));
  });

  it('cuts a long paragraph of lines that start with markup: bold names are parsed past LONG_BLOCK units', () => {
    const lines = Array.from({ length: 2_000 }, (_, i) => `**Alice** : point ${i}, relire le planning des arrosages du jardin.`);
    const doc = lines.join('\n');
    expect(doc.length).toBeGreaterThan(4 * LONG_BLOCK);
    const state = EditorState.create({ doc, extensions: [noteMarkdown] });
    let bold = 0;
    ensureSyntaxTree(state, doc.length, 10_000)!.iterate({ enter: (n) => void (n.name === 'StrongEmphasis' && bold++) });
    expect(bold).toBe(lines.length);
  });

  /** A made-up note of at least `bytes` UTF-16 units without blank lines: `line(i)` lines, in a fence if `fenced`. */
  const longNote = (bytes: number, line: (i: number) => string, fenced = false) => {
    const lines: string[] = fenced ? ['```'] : [];
    for (let size = 0, i = 0; size < bytes; i++) size += lines[lines.push(line(i)) - 1].length + 1;
    if (fenced) lines.push('```');
    return lines.join('\n');
  };
  const proseLine = (i: number) => `Relevé ${i} du carnet : arrosage, semis et outils du jardin partagé.`;
  /** Notes that hold no cut paragraph: one tight list, one checklist, one fenced block of code. */
  const otherShapes = [
    ['that is one tight list', (i: number) => `- point ${i} du carnet : arrosage, semis et outils du jardin partagé.`, false],
    ['that is one checklist', (i: number) => `- [${i % 3 ? ' ' : 'x'}] tâche ${i} : arroser, semer et ranger les outils du jardin.`, false],
    ['that is one fenced code block', (i: number) => `arroser(bac_${i}, "semis et outils du jardin partagé", ${i % 7});`, true],
  ] as const;
  const wheres = [
    ['at its start', (_: number) => 200],
    ['in its middle', (size: number) => size / 2],
    ['near its end', (size: number) => size - 300],
  ] as const;

  /**
   * Keys typed one after the other at `from` in `doc`, parsed whole first: a line break every third
   * key, `x` otherwise. `complete` tells whether the tree stayed complete after each, within the
   * time an update gives the parser.
   */
  const typist = (doc: string, from: number, language: Language = noteMarkdown) => {
    let state = EditorState.create({ doc, extensions: [language] });
    expect(ensureSyntaxTree(state, state.doc.length, 10_000)).not.toBeNull();
    state = state.update({}).state;
    let i = 0;
    let complete = true;
    const key = () => {
      state = state.update({ changes: { from: from + i, insert: i % 3 === 1 ? '\n' : 'x' } }).state;
      i++;
      // Still complete: the next keys reuse it too.
      complete &&= syntaxTree(state).length === state.doc.length;
    };
    return { key, complete: () => complete };
  };

  for (const [where, at] of wheres)
    it(`a key or a line break typed ${where} in a parsed 1 MiB note without blank lines costs about what it costs in a 64 KiB one`, () => {
      // Only the paragraph's cut around the key is parsed again, so the cost does not grow with the
      // note (a full reparse of 1 MiB takes 75 to 110 ms). Compared with a 64 KiB note rather than
      // a fixed time, which a slow CI runner (Windows) went past.
      const smallNote = typist(longNote(64 * 1024, proseLine), at(64 * 1024));
      const bigNote = typist(longNote(1024 * 1024, proseLine), at(1024 * 1024));
      const [small, big] = bestOfEach(smallNote.key, bigNote.key);
      expect(smallNote.complete() && bigNote.complete()).toBe(true);
      expect(big, `1 MiB ${big} ms, 64 KiB ${small} ms`).toBeLessThanOrEqual(2 * small + 1);
    }, 30_000);

  for (const [shape, line, fenced] of otherShapes)
    it(`a key typed in a parsed 1 MiB note ${shape} reads only the text around it, or the fence once`, () => {
      // Counted in characters the parser reads, not timed, so the check does not depend on the speed
      // of the machine (a CI runner is several times slower and noisier). The clock is stopped while
      // a key is parsed: past the 20 ms an update gives it, the parser stops and reads part of the
      // text again when it resumes, which a slow machine would count too. A key in the list reads the
      // items around it wherever it is (before the cuts between items, from the list's start: about
      // 2,000,000 characters a key in its middle); one in the fence reads the fence again (its end
      // depends on every line), but nothing back from the key to a blank line (up to 1.55 MB).
      const doc = longNote(1024 * 1024, line, fenced);
      const most: Record<string, number> = {};
      for (const [where, at] of wheres) {
        const counted = countingMarkdown();
        const note = typist(doc, at(doc.length), counted.language);
        most[where] = 0;
        for (let i = 0; i < 10; i++) {
          counted.reset();
          const clock = vi.spyOn(Date, 'now').mockReturnValue(Date.now());
          try {
            note.key();
          } finally {
            clock.mockRestore();
          }
          most[where] = Math.max(most[where], counted.read());
        }
        expect(note.complete(), where).toBe(true);
        expect(most[where], where).toBeLessThan(fenced ? 1.1 * doc.length : 20_000);
      }
      // Wherever the key is, about what it costs at the note's start.
      for (const [where] of wheres.slice(1))
        expect(most[where], `${where}: ${most[where]} characters, at its start ${most['at its start']}`).toBeLessThanOrEqual(
          2 * most['at its start'] + 2_000,
        );
    }, 30_000);

  // Seed 7: a note without blank lines. The others mix in blank lines and runs of list items after
  // cut paragraphs, where the old tree is reused up to a blank line instead of a cut.
  // A correctness fuzz, not a time budget: seed 7 takes about 4 s alone and 6 s on a loaded CI
  // runner, past Vitest's default 5 s, so each seed gets room to finish.
  const FUZZ_TIMEOUT_MS = 30_000;
  for (const [seed0, mixed, edits] of [
    [7, false, 600],
    [3, true, 200],
    [19, true, 200],
    [101, true, 200],
  ] as const)
    it(`an incrementally parsed note always has the tree of a fresh parse (seed ${seed0})`, () => {
      // A seeded pseudo-random walk of edits in a 60 KB note, with markup and lines that start
      // blocks; after each, the tree reused across edits must equal a fresh one.
      let seed: number = seed0;
      // The high bits of a linear congruential generator: its low bits repeat with a short period.
      const rand = (n: number) => Math.floor(((seed = (Math.imul(seed, 1_103_515_245) + 12_345) >>> 0) / 2 ** 32) * n);
      const prose = ['Relevé', '**gras**', '*Note*', '`cmd`', 'texte', 'du jardin', '[a](steno:note/1)'];
      const marks = ['| a |', '- point', '1. un', '> cité', '# titre', '===', '---', '<u>', '[x]: y', ''];
      const word = () => (rand(30) ? prose[rand(prose.length)] : marks[rand(marks.length)]);
      const line = () => [rand(24) ? prose[rand(prose.length)] : marks[rand(marks.length)], ...Array.from({ length: rand(6) }, word)].join(' ');
      const lines: string[] = [];
      for (let size = 0; size < 60_000; ) {
        // Mixed: now and then a blank line, alone or around a run of list items.
        if (mixed && rand(40) === 0) lines.push('', ...Array.from({ length: rand(30) }, (_, i) => `- point ${i} de la liste`), ...(rand(2) ? [''] : []));
        size += lines[lines.push(line()) - 1].length + 1;
      }
      let state = EditorState.create({ doc: lines.join('\n'), extensions: [noteMarkdown] });
      // Enough cuts for the edits to land after one: top-level paragraphs one line break apart.
      let cuts = 0;
      ensureSyntaxTree(state, state.doc.length, 10_000)!.topNode.cursor().iterate((n) => {
        const prev = n.node.prevSibling;
        if (n.name === 'Paragraph' && prev?.name === 'Paragraph' && n.from - prev.to <= 4) cuts++;
        return n.name === 'Document';
      });
      expect(cuts).toBeGreaterThan(mixed ? 15 : 40);
      if (mixed) expect(state.doc.toString()).toMatch(/\n\n- point 0 de la liste/);
      const shape = (st: EditorState) => {
        const out: string[] = [];
        ensureSyntaxTree(st, st.doc.length, 10_000)!.iterate({ enter: (n) => void out.push(`${n.name}@${n.from}-${n.to}`) });
        return out.join(' ');
      };
      /** The starts of the cut paragraphs in `st`'s (complete) tree. */
      const cutStarts = (st: EditorState) => {
        const out: number[] = [];
        syntaxTree(st).topNode.cursor().iterate((n) => {
          const prev = n.node.prevSibling;
          if (n.name === 'Paragraph' && prev?.name === 'Paragraph' && /^[ \t]*\n[ \t]*$/.test(st.doc.sliceString(prev.to, n.from))) out.push(n.from);
          return n.name === 'Document';
        });
        return out;
      };
      // Aimed at the line right after a cut line, which decided the cut with it: turned into a
      // setext underline, a thematic break or a delimiter row, given a pipe, or pushed down by a
      // line break. The edit then lies one line break after the cut: reusing the tree up to the
      // cut would keep a cut a fresh parse no longer makes.
      const aimed = ['===', '---', '| --- |', '|', '\n'];
      for (let i = 0; i < edits; i++) {
        let from = rand(state.doc.length);
        let del = rand(4) === 0 ? Math.min(rand(40), state.doc.length - from) : 0;
        let insert = ['x', '\n', ' | ', '\n- ', '**', '\n===', '', '\n\n'][rand(mixed ? 8 : 7)];
        const starts = rand(3) === 0 ? cutStarts(state) : [];
        if (starts.length) {
          const next = state.doc.lineAt(starts[rand(starts.length)]).number + 1;
          if (next <= state.doc.lines) {
            const line = state.doc.line(next);
            const kind = rand(aimed.length);
            insert = aimed[kind];
            from = line.from;
            // The first three replace the line; a pipe or a line break is inserted at its start.
            del = kind < 3 ? line.length : 0;
          }
        }
        state = state.update({ changes: { from, to: from + del, insert } }).state;
        const fresh = EditorState.create({ doc: state.doc, extensions: [noteMarkdown] });
        expect(shape(state), `edit ${i} at ${from}`).toBe(shape(fresh));
      }
    }, FUZZ_TIMEOUT_MS);

  for (const seed0 of [5, 23, 71])
    it(`an incrementally parsed note of lists always has the tree of a fresh parse (seed ${seed0})`, () => {
      // Top-level lists are reused up to a cut between two items: tight and loose lists, checklists,
      // ordered lists, lists nesting others, fences, tables and HTML in their items, lazy
      // continuation lines, and a paragraph, a table or a fence right after a list. After each edit,
      // the tree reused across edits must equal a fresh one.
      let seed: number = seed0;
      const rand = (n: number) => Math.floor(((seed = (Math.imul(seed, 1_103_515_245) + 12_345) >>> 0) / 2 ** 32) * n);
      const pick = <T,>(a: readonly T[]) => a[rand(a.length)];
      const inItem = [
        ['  - sous-point du bac'],
        ['  - [ ] sous-tâche', '    1. détail de la sous-tâche'],
        ['suite du point, sans retrait'],
        ['  suite du point, avec retrait'],
        ['  ```', '  - pas un point', '  ```'],
        ['  | Jour | Tâche |', '  | --- | --- |', '  | lundi | arroser |'],
        ['  <div>', '  - pas un point non plus'],
        ['  > cité dans le point'],
        ['', '  second paragraphe du point'],
      ];
      const list = () => {
        const kind = rand(5);
        const n = 3 + rand(rand(4) ? 40 : 200);
        const loose = rand(6) === 0;
        const marker = pick(['-', '*', '+']);
        const delimiter = pick(['.', ')']);
        const out: string[] = [];
        for (let k = 0; k < n; k++) {
          if (loose && k) out.push('');
          const text = rand(5) ? `point ${k} du **jardin**` : `point ${k}`;
          if (kind === 0) out.push(`${k + 1}${delimiter} ${text}`);
          else if (kind === 1) out.push(`- [${rand(2) ? ' ' : 'x'}] ${text}`);
          else out.push(`${marker} ${text}`);
          if (rand(2) === 0) out.push(...pick(inItem));
        }
        return out;
      };
      const after = [
        ['Fin de la liste, sans ligne vide.'],
        ['| Jour | Tâche |', '| --- | --- |', '| mardi | tailler |'],
        ['```', '- dans la clôture', '```'],
        ['# Titre suivant'],
        ['---'],
        ['<div>', '- dans le bloc HTML', '</div>'],
      ];
      const lines: string[] = [];
      for (let size = 0; size < 40_000; ) {
        const prose = [`Relevé ${rand(100)} du **carnet** du jardin.`];
        // Now and then a fence right after a paragraph: both are top-level blocks, one line apart.
        if (rand(2)) prose.push('```', ...Array.from({ length: 1 + rand(30) }, (_, k) => `arroser(bac_${k});`), '```');
        const block = rand(3) ? [...list(), ...(rand(2) ? pick(after) : [])] : prose;
        if (rand(3) === 0) block.push('');
        lines.push(...block);
        size += block.join('\n').length + 1;
      }
      let state = EditorState.create({ doc: lines.join('\n'), extensions: [noteMarkdown] });
      const shape = (st: EditorState) => {
        const out: string[] = [];
        ensureSyntaxTree(st, st.doc.length, 10_000)!.iterate({ enter: (n) => void out.push(`${n.name}@${n.from}-${n.to}`) });
        return out.join(' ');
      };
      /** The starts of the top-level list items and fenced code blocks in `st`'s tree. */
      const targets = (st: EditorState) => {
        const out: number[] = [];
        let fences = 0;
        ensureSyntaxTree(st, st.doc.length, 10_000)!.topNode.cursor().iterate((n) => {
          if (n.name === 'ListItem' || n.name === 'FencedCode') out.push(n.from);
          if (n.name === 'FencedCode') fences++;
          return n.name === 'Document' || n.name === 'BulletList' || n.name === 'OrderedList';
        });
        return Object.assign(out, { fences });
      };
      expect(targets(state).length).toBeGreaterThan(500);
      expect(targets(state).fences).toBeGreaterThan(10);
      // Aimed at a top-level item's or fence's first line or the line after, which decided where the
      // block before ended, at its start or just after its marker: the marker broken (`-x`, two
      // backticks), removed, changed or indented, a line break or a blank line typed, or the rest of
      // the line replaced by a fence, a delimiter row, a thematic break or an underline.
      const aimed = ['x', '', '  ', '* ', '1. ', '\n', '\n\n', '```', '| --- |', '---', '==='];
      for (let i = 0; i < 300; i++) {
        let from = rand(state.doc.length);
        let del = rand(4) === 0 ? Math.min(rand(40), state.doc.length - from) : 0;
        let insert = pick(['x', '\n', '- ', '  ', '\n- ', '\n\n', '```', '\n```\n', ' | ', '1. ', '> ', '<div>', '']);
        const starts = rand(2) === 0 ? targets(state) : [];
        if (starts.length) {
          const at = state.doc.lineAt(starts[rand(starts.length)]).number + rand(2);
          if (at <= state.doc.lines) {
            const line = state.doc.line(at);
            const kind = rand(aimed.length);
            insert = aimed[kind];
            from = line.from + Math.min(rand(3), line.length);
            // The first five replace up to two characters or go before them, line breaks are typed
            // there, and the rest replace the rest of the line.
            del = kind < 5 ? Math.min(rand(3), line.to - from) : kind < 7 ? 0 : line.to - from;
          }
        }
        state = state.update({ changes: { from, to: from + del, insert } }).state;
        const fresh = EditorState.create({ doc: state.doc, extensions: [noteMarkdown] });
        expect(shape(state), `edit ${i} at ${from}`).toBe(shape(fresh));
      }
    }, FUZZ_TIMEOUT_MS);

  it('a key typed after a blank line, a long list and a paragraph cut before them does not parse the list again', () => {
    // A paragraph with cuts, a blank line, 12,000 list items (300 KB), a blank line, a short
    // paragraph: the old tree is reused up to the last blank line, not up to the earlier cut.
    // Counted in characters the parser reads rather than timed, so the check does not depend on
    // the speed of the machine: about 8.6 KB per key (stock markdown: 430 characters), and
    // 170 KB without the fix, which also leaves the tree incomplete.
    const prose = Array.from({ length: 400 }, (_, i) => `Relevé ${i} du carnet : arrosage, semis et outils du jardin partagé.`);
    const items = Array.from({ length: 12_000 }, (_, i) => `- point ${i} de la liste`);
    const doc = [...prose, '', ...items, '', 'Fin du carnet.'].join('\n');
    const counted = countingMarkdown();
    let state = EditorState.create({ doc, extensions: [counted.language] });
    expect(ensureSyntaxTree(state, state.doc.length, 10_000)).not.toBeNull();
    state = state.update({}).state;
    for (let i = 0; i < 10; i++) {
      counted.reset();
      state = state.update({ changes: { from: state.doc.length, insert: 'x' } }).state;
      expect(counted.read(), `key ${i}`).toBeLessThan(20_000);
      // CodeMirror stops a reparse after 20 ms and finishes it later: a stall of the machine must
      // not change what the next key reuses.
      expect(ensureSyntaxTree(state, state.doc.length, 10_000)).not.toBeNull();
    }
  });

  it('decorating a 3 KB range of a 1 MiB single-line document costs about what it costs in a 64 KiB one', () => {
    // One made-up line of sentences with references and markup: nothing may read it whole, so a
    // 3 KB range costs about the same in a 64 KiB line and in a 1 MiB one. Compared with the
    // smaller line rather than a fixed time, which a slow CI runner (Windows) went past: reading the
    // whole line would cost about 16 times more. Parsed as the editor does (`noteMarkdown`): stock
    // markdown makes the line one paragraph of tens of thousands of nodes, and finding the range
    // among them grows with the line (about 5 times slower at 1 MiB on the Windows runner).
    const sentence =
      'Relevé du **jardin** partagé, voir [Réunion de quartier](steno:meeting/m7) et [Liste](steno:note/12), puis `arroser`. ';
    const decorate = (bytes: number, at: number) => {
      const doc = sentence.repeat(Math.ceil(bytes / sentence.length));
      let state = EditorState.create({ doc, extensions: [noteMarkdown] });
      expect(state.doc.lines).toBe(1);
      ensureSyntaxTree(state, at + 3_000, 10_000);
      state = state.update({}).state;
      return () => void previewDecorations(state, [{ from: at, to: at + 3_000 }]);
    };
    const [small, big] = bestOfEach(decorate(64 * 1024, 30_000), decorate(1024 * 1024, 500_000));
    expect(big, `1 MiB ${big} ms, 64 KiB ${small} ms`).toBeLessThanOrEqual(2 * small + 1);
    // Building and parsing the 1 MiB line is not timed, and takes over 5 s (Vitest's default) on
    // the Windows CI runner.
  }, 30_000);
});

describe('parseToEnd without requestIdleCallback (WebKit: macOS and Linux)', () => {
  // A 300 KB note without blank lines: more than CodeMirror parses ahead of the visible part.
  const doc = Array.from({ length: 4_400 }, (_, i) => `Relevé ${i} du carnet : arrosage, semis et outils du jardin partagé.`).join('\n');
  let parent: HTMLElement;
  const open = (withPlugin = true) => {
    parent = document.createElement('div');
    document.body.appendChild(parent);
    return new EditorView({ state: EditorState.create({ doc, extensions: [noteMarkdown, ...(withPlugin ? [parseToEnd] : [])] }), parent });
  };
  /** Runs the timers a pause at a time, as the page would between slices, up to `limit` pauses. */
  const idle = (v: EditorView, limit = 2_000) => {
    for (let i = 0; i < limit && !syntaxTreeAvailable(v.state, v.state.doc.length); i++) vi.advanceTimersByTime(10);
  };
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal('requestIdleCallback', undefined);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('finishes the parse of a 300 KB note through setTimeout, then schedules nothing more', () => {
    expect(doc.length).toBeGreaterThan(300_000);
    expect(doc).not.toContain('\n\n');
    // Without the plugin, CodeMirror stops short of the end.
    const stock = open(false);
    idle(stock, 200);
    expect(syntaxTreeAvailable(stock.state, stock.state.doc.length)).toBe(false);
    stock.destroy();
    expect(vi.getTimerCount()).toBe(0);

    const v = open();
    expect(vi.getTimerCount()).toBeGreaterThan(0);
    idle(v);
    expect(syntaxTreeAvailable(v.state, v.state.doc.length)).toBe(true);
    // The step that finds the tree complete schedules no other.
    vi.advanceTimersByTime(1_000);
    expect(vi.getTimerCount()).toBe(0);
    v.destroy();
  });

  it('stops when the editor is destroyed', () => {
    const v = open();
    expect(vi.getTimerCount()).toBeGreaterThan(0);
    v.destroy();
    expect(vi.getTimerCount()).toBe(0);
  });
});
