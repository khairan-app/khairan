import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount, unmount } from 'svelte';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runScopeHandlers, type EditorView } from '@codemirror/view';
import { createNoteEditor } from '../editor/noteEditor';
import { citationNotice, chipsIn, references, referencesIn, refreshWikilinks, retitle, setResolved, setWikilinks, updateTitles, type ReferenceHost } from '../editor/references';
import { REFERENCE_SCAN } from '../editor/linkMatch';
import { LONG_BLOCK, noteMarkdown } from '../editor/noteMarkdown';
import { ensureSyntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { toasts } from '../ui.svelte';
import {
  formatAddress,
  parseAddress,
  referenceRoute,
  referenceText,
  scanReferences,
  scanEmbeds,
  scanWikilinks,
  titleLabel,
} from '../references';
import { memoFirstLine } from '../memos';
import type { LinkRef, MemosChanged, MemoSummary, ResolvedLink } from '../types';
import NoteEditor from '../components/NoteEditor.svelte';

// The events the components listen to, sent by the tests (the rest of the API as it is).
const events = vi.hoisted(() => new Map<string, Set<(p: unknown) => void>>());
vi.mock('../api', async (original) => ({
  ...(await original<typeof import('../api')>()),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = events.get(name) ?? new Set();
    set.add(f);
    events.set(name, set);
    return () => set.delete(f);
  },
}));

const FIXTURES = join(__dirname, '..', '..', '..', '..', '..', 'fixtures', 'references');
const table = <T>(name: string): T => JSON.parse(readFileSync(join(FIXTURES, name), 'utf8')) as T;

type AddressCase = { address: string; ref: LinkRef | null };
type BodyCase = {
  body: string;
  refs: { label: string; kind: string; target: string; embed: boolean }[];
  search_text: string;
};

let view: EditorView | undefined;

// CodeMirror reports a focus change 10 ms after the DOM event.
const settle = () => new Promise((r) => setTimeout(r, 20));

function host(over: Partial<ReferenceHost> = {}): ReferenceHost {
  return {
    // Never answers unless the test says so: the chips keep what the test dispatched.
    resolve: vi.fn(() => new Promise<ResolvedLink[]>(() => {})),
    find: vi.fn(async () => []),
    createNote: vi.fn(async () => null),
    open: vi.fn(),
    picked: vi.fn(),
    ...over,
  };
}

function make(doc: string, cursor: number, h: ReferenceHost = host()): EditorView {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = createNoteEditor(parent, {
    doc,
    label: 'Texte de la note',
    placeholder: 'Écrire…',
    onChange: () => {},
    onBlur: () => {},
    openLink: () => {},
    extensions: [references(h)],
  });
  view.dispatch({ selection: { anchor: cursor } });
  return view;
}

async function focus(v: EditorView) {
  v.focus();
  await settle();
  expect(v.hasFocus).toBe(true);
}

const resolved = (over: Partial<ResolvedLink> & Pick<ResolvedLink, 'kind' | 'target'>): ResolvedLink => ({
  status: 'found',
  title: null,
  date: null,
  meeting_id: null,
  segment_id: null,
  person_key: null,
  confidential: false,
  ...over,
});

const MEETING = resolved({
  kind: 'meeting',
  target: 'm1',
  title: 'Point budget Cygne',
  date: '2026-03-12T10:00:00+01:00',
  meeting_id: 'm1',
});

const chip = (v: EditorView) => v.contentDOM.querySelector<HTMLElement>('.cm-ref');
const firstLine = (v: EditorView) => v.contentDOM.querySelector<HTMLElement>('.cm-line')?.textContent ?? '';

function mousedown(el: Element, mod = false) {
  el.dispatchEvent(
    new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, metaKey: mod, ctrlKey: mod }),
  );
}

afterEach(() => {
  vi.useRealTimers();
  view?.destroy();
  view = undefined;
  document.body.innerHTML = '';
});

describe('references grammar', () => {
  it('parses every address of the shared table like the core', () => {
    const cases = table<AddressCase[]>('addresses.json');
    expect(cases.length).toBeGreaterThanOrEqual(20);
    for (const c of cases) {
      const got = parseAddress(c.address);
      expect(got, c.address).toEqual(c.ref);
      if (got) expect(formatAddress(got)).toBe(c.address);
    }
  });

  it('reads every wikilink of the shared table like the core', () => {
    const cases = table<{ body: string; links: [string, string][] }[]>('wikilinks.json');
    expect(cases.length).toBeGreaterThanOrEqual(30);
    for (const c of cases) {
      const got = scanWikilinks(c.body);
      expect(got.map((w) => [w.name, w.text]), c.body).toEqual(c.links);
      for (const w of got) expect(c.body.slice(w.from, w.to)).toMatch(/^\[\[[^[\]]+\]\]$/);
    }
  });

  it('reads every embedded file of the shared table like the core', () => {
    const cases = table<{ body: string; embeds: [string, string][] }[]>('embeds.json');
    expect(cases.length).toBeGreaterThanOrEqual(25);
    for (const c of cases) {
      const got = scanEmbeds(c.body);
      expect(got.map((e) => [e.target, e.label]), c.body).toEqual(c.embeds);
      for (const e of got) expect(c.body.slice(e.from, e.to), c.body).toMatch(/^!\[.*[\])]$/);
    }
  });

  it('bounds an embedded path as the core does, and reads long lines in linear time', () => {
    for (const [n, held] of [[1_000, 1], [1_001, 0]]) {
      const path = `${'a'.repeat(n - 4)}.png`;
      expect(scanEmbeds(`![[${path}]]`)).toHaveLength(held);
      expect(scanEmbeds(`![](${path})`)).toHaveLength(held);
    }
    const started = performance.now();
    for (const unit of ['![', '![[', '![[a.png', '![](', '![](<', '![](a "', '![a](b.png', '![](((']) scanEmbeds(unit.repeat(400_000 / unit.length));
    expect(performance.now() - started).toBeLessThan(5_000);
  });

  it('reads a 1 MiB line of brackets or wikilinks in linear time', () => {
    const started = performance.now();
    for (const unit of ['[', '[[a', '[[a]', '[[a]](', '![[']) expect(scanWikilinks(unit.repeat((1 << 20) / unit.length))).toEqual([]);
    expect(scanWikilinks('[[a]]'.repeat(200_000))).toHaveLength(200_000);
    expect(performance.now() - started).toBeLessThan(5_000);
  });

  it('scans every body of the shared table like the core', () => {
    for (const c of table<BodyCase[]>('bodies.json')) {
      const got = scanReferences(c.body);
      expect(
        got.map((r) => ({ label: r.label, kind: r.ref.kind, target: r.ref.target, embed: r.embed })),
        c.body,
      ).toEqual(c.refs);
      for (const r of got) {
        const whole = c.body.slice(r.from, r.to);
        expect(whole.startsWith(r.embed ? '![' : '['), c.body).toBe(true);
        expect(whole.endsWith(`](${formatAddress(r.ref)})`), c.body).toBe(true);
        expect(c.body.slice(r.labelFrom - 1, r.labelTo + 2), c.body).toBe(`[${c.body.slice(r.labelFrom, r.labelTo)}](`);
      }
      expect(referenceText(c.body), c.body).toBe(c.search_text);
    }
  });

  it('shows a chip in the editor for exactly the references the scanner (and the core) counts', () => {
    // The editor hides chips in the syntax tree's fenced code, the scanner skips the fences it
    // follows itself: a fence in a quote or a list item must be code for both.
    for (const c of table<BodyCase[]>('bodies.json')) {
      const state = EditorState.create({ doc: c.body, extensions: [noteMarkdown] });
      ensureSyntaxTree(state, state.doc.length, 5_000);
      const chips = referencesIn(state, [{ from: 0, to: state.doc.length }]);
      expect(chips.map((r) => [r.from, r.to]), c.body).toEqual(scanReferences(c.body).map((r) => [r.from, r.to]));
    }
  });

  it('skips a fence in a quote or a list item in linear time', () => {
    const scan = (body: string) => {
      const start = performance.now();
      expect(scanReferences(body)).toEqual([]);
      return performance.now() - start;
    };
    const size = 1 << 20;
    // A fence inside 32 nested containers that never closes, over 1 MiB of code lines; then
    // 1 MiB of blank lines under deep list items, and a 1 MiB line of list markers.
    const deep = '- '.repeat(31) + '> ```\n';
    const line = '  '.repeat(31) + '> [a](steno:note/1)\n';
    const times = [
      scan(deep + line.repeat(Math.floor(size / line.length))),
      scan('- '.repeat(32) + 'x\n' + '\n'.repeat(size) + '```\n[a](steno:note/1)'),
      scan('- '.repeat(size / 2) + 'x\n```\n[a](steno:note/1)'),
    ];
    for (const t of times) expect(t).toBeLessThan(2_000);
  });
});

describe('long lines', () => {
  it('stay fast whatever the nesting of brackets', () => {
    const MIB = 1 << 20;
    const fill = (one: string) => one.repeat(Math.ceil(MIB / one.length));
    // Nested `[`…`]` in groups of 400, so every `[` has its `]` within the label limit. Measuring
    // each label's bytes by walking it costs up to 1000 steps per `[` (about 25 times a plain
    // line); prefix sums keep it close to plain text. Compared with a plain line of the same
    // size, so a slow CI runner does not matter.
    const nested = fill('['.repeat(400) + ']'.repeat(400));
    const plain = fill('Une ligne ordinaire, sans crochet. ');
    const time = (body: string) => {
      const started = performance.now();
      expect(scanReferences(body)).toEqual([]);
      return performance.now() - started;
    };
    time(plain);
    time(nested); // warm up
    expect(time(nested)).toBeLessThan(time(plain) * 10 + 50);
    // Nested `[`…`](`: still no reference, and the text is kept as is.
    const links = fill('['.repeat(400) + ']('.repeat(400));
    expect(scanReferences(links)).toEqual([]);
    expect(referenceText(links)).toBe(links);
  });

  it('referencesIn reads a long line around the ranges only, and finds a reference partly inside one', () => {
    const fill = (n: number) => 'x'.repeat(n);
    // A reference ending inside the range whose label (1000 bytes) starts far before it, one
    // starting inside it and ending after, one far away on the same line.
    const longLabel = `[${'l'.repeat(1_000)}](steno:note/1)`;
    const far = '[Loin](steno:note/9)';
    const before = fill(10_000) + far + fill(40_000);
    const doc = before + longLabel + 'abc' + '[Après](steno:meeting/m2)' + fill(60_000);
    const state = EditorState.create({ doc, extensions: [markdownLanguage] });
    expect(state.doc.lines).toBe(1);
    const start = before.length + longLabel.length - 5; // inside `(steno:note/1)`
    const range = { from: start, to: start + 10 }; // into `[Après]`
    const found = referencesIn(state, [range]);
    expect(found.map((r) => r.ref)).toEqual([
      { kind: 'note', target: '1' },
      { kind: 'meeting', target: 'm2' },
    ]);
    expect(found[0].from).toBe(before.length);
    expect(range.from - found[0].from).toBeLessThan(REFERENCE_SCAN);
    // Two ranges of the same line read it once: no reference comes back twice.
    expect(referencesIn(state, [range, { from: range.to + 20, to: range.to + 30 }])).toEqual(found);
    // The whole line, when asked for.
    expect(referencesIn(state, [{ from: 0, to: doc.length }])).toHaveLength(3);
  });

  it('referencesIn reads a line of up to LONG_BLOCK units whole: a code span across the window edge changes nothing', () => {
    // From 2,000 units before the reference, a reading would start inside the first code span and
    // pair its closing backtick with the next span's opening one, hiding the reference.
    const head = 'Avant `ranger la cabane` ';
    const ref = '[Atelier du jeudi](steno:note/2)';
    const at = REFERENCE_SCAN + head.indexOf('cabane');
    const doc = head + 'z'.repeat(at - head.length) + ref + ' puis `arroser` ' + 'w'.repeat(380);
    expect(doc.length).toBeGreaterThan(2_400);
    expect(doc.length).toBeLessThanOrEqual(LONG_BLOCK);
    const state = EditorState.create({ doc, extensions: [markdownLanguage] });
    const found = referencesIn(state, [{ from: at + 1, to: at + 1 }]);
    expect(found.map((r) => [r.from, r.ref])).toEqual([[at, { kind: 'note', target: '2' }]]);
  });

  it('referencesIn reads a huge line from its start, with code spans, within its first LONG_BLOCK units', () => {
    // A code span from 100 to about 3,000 holds a reference: the core does not count it.
    const code = '`' + 'c'.repeat(1_400) + ' [Dans le code](steno:note/1) ' + 'c'.repeat(1_400) + '`';
    const doc = 'a'.repeat(100) + code + ' [Dehors](steno:note/2) ' + 'b'.repeat(50_000);
    const state = EditorState.create({ doc, extensions: [markdownLanguage] });
    const inCode = doc.indexOf('[Dans');
    // The window around 2,600 would start at 600, inside the code span.
    const found = referencesIn(state, [{ from: 2_600, to: 2_700 }]).map((r) => r.ref.target);
    expect(found).toEqual(['2']);
    expect(referencesIn(state, [{ from: inCode + 3, to: inCode + 3 }])).toEqual([expect.objectContaining({ ref: { kind: 'note', target: '2' } })]);
  });

  it('referencesIn finds every reference of a visible part of a huge line, wherever the window starts', () => {
    const sentence =
      'Relevé du **jardin** partagé, voir [Réunion de quartier](steno:meeting/m7) et [Liste](steno:note/12), puis `arroser`. ';
    const doc = sentence.repeat(Math.ceil(300_000 / sentence.length));
    const state = EditorState.create({ doc, extensions: [markdownLanguage] });
    const all = [...doc.matchAll(/\[(?:Réunion de quartier|Liste)\]\(steno:[a-z]+\/[a-z0-9]+\)/g)].map((m) => m.index!);
    // Every offset of one sentence, so some windows start inside `arroser`.
    for (let o = 100_000; o < 100_000 + sentence.length; o++) {
      const range = { from: o, to: o + 3_000 };
      const want = all.filter((i) => i < range.to && i + 20 > range.from);
      const got = referencesIn(state, [range]).map((r) => r.from);
      for (const i of want) expect(got, `window at ${o}`).toContain(i);
    }
  });

  it('still refuses a label over 1000 bytes and accepts one of 1000', () => {
    const at = (n: number) => `[${'é'.repeat(n / 2)}](steno:note/1)`;
    expect(scanReferences(at(1_000))).toHaveLength(1);
    expect(scanReferences(at(1_002))).toHaveLength(0);
  });
});

describe('titleLabel', () => {
  it('collapses whitespace runs and newlines, trims, and escapes', () => {
    expect(titleLabel('  Budget\n\n  [v2]\t Cygne \n')).toBe('Budget \\[v2\\] Cygne');
    const label = titleLabel('Point\nbudget');
    expect(scanReferences(`[${label}](steno:note/1)`)).toHaveLength(1);
  });

  it('makes a reference of any title the core gives, cut to 240 characters (#1155)', () => {
    // The longest the core gives (`MAX_LABEL_CHARS`, `core/links.rs`), of 4-byte characters and
    // characters the label escapes: a 3,000-byte action title picked in `@` still makes a reference.
    for (const title of [`${'😀'.repeat(239)}…`, `${'[]'.repeat(119)}x…`]) {
      expect(scanReferences(`[${titleLabel(title)}](steno:action/2026-03-12-1000-point-budget-cygne/41)`), title).toHaveLength(1);
    }
  });
});

describe('reference chips', () => {
  it('names a confidential target in the accessible name', () => {
    const v = make('Voir [Ancien](steno:meeting/m1) ici', 0);
    v.dispatch({ effects: setResolved.of([{ ...MEETING, confidential: true }]) });
    expect(chip(v)?.getAttribute('aria-label')).toContain('Confidentiel');
    v.dispatch({ effects: setResolved.of([{ ...MEETING, confidential: false }]) });
    expect(chip(v)?.getAttribute('aria-label')).not.toContain('Confidentiel');
  });

  const doc = 'Voir [Ancien](steno:meeting/m1) ici';
  // `[` of the reference, and the offset just past its `)`.
  const from = doc.indexOf('[');
  const to = doc.indexOf(')') + 1;

  it('shows a chip with the current title off the reference', () => {
    const v = make(doc, 0);
    v.dispatch({ effects: setResolved.of([MEETING]) });
    const c = chip(v);
    expect(c).not.toBeNull();
    expect(c?.classList.contains('cm-ref-meeting')).toBe(true);
    expect(c?.getAttribute('role')).toBe('link');
    expect(c?.getAttribute('data-ref')).toBe('meeting/m1');
    expect(c?.textContent).toContain('Point budget Cygne');
    expect(c?.textContent).toContain('12 mars');
    expect(c?.getAttribute('aria-label')).toContain('Réunion : Point budget Cygne');
    expect(v.contentDOM.textContent).not.toContain('steno:');
    expect(v.contentDOM.textContent).not.toContain('Ancien');
  });

  it('shows the typed label until resolved', () => {
    const v = make(doc, 0);
    const c = v.contentDOM.querySelector('.cm-ref-pending');
    expect(c).not.toBeNull();
    expect(c?.textContent).toContain('Ancien');
    expect(v.contentDOM.textContent).not.toContain('steno:');
  });

  it('strikes a deleted target and says « Supprimé »', () => {
    const v = make(doc, 0);
    v.dispatch({ effects: setResolved.of([resolved({ kind: 'meeting', target: 'm1', status: 'deleted' })]) });
    const c = v.contentDOM.querySelector('.cm-ref-deleted');
    expect(c).not.toBeNull();
    expect(c?.querySelector('.cm-ref-title')?.textContent).toBe('Ancien');
    expect(c?.textContent).toContain('Supprimé');
  });

  it('says « Plus dans le compte rendu » for an action gone from the summary', () => {
    const v = make('À faire : [Relancer Paul Mercier](steno:action/m1/4)', 0);
    v.dispatch({
      effects: setResolved.of([
        resolved({ kind: 'action', target: 'm1/4', status: 'not_in_report', title: 'Relancer Paul', meeting_id: 'm1' }),
      ]),
    });
    const c = v.contentDOM.querySelector('.cm-ref-moved');
    expect(c).not.toBeNull();
    expect(c?.querySelector('.cm-ref-title')?.textContent).toBe('Relancer Paul Mercier');
    expect(c?.textContent).toContain('Plus dans le compte rendu');
  });

  it('shows the raw reference when a selection overlaps it, not when the cursor is at its edge', async () => {
    const v = make(doc, doc.length);
    await focus(v);
    // Same line, outside the reference: still a chip (per element, not per line).
    expect(chip(v)).not.toBeNull();
    for (const at of [from, to]) {
      v.dispatch({ selection: { anchor: at } });
      expect(chip(v), `cursor at ${at}`).not.toBeNull();
    }
    v.dispatch({ selection: { anchor: from + 2 } });
    expect(chip(v)).toBeNull();
    expect(firstLine(v)).toContain('[Ancien](steno:meeting/m1)');
    v.dispatch({ selection: { anchor: 0, head: from + 1 } });
    expect(chip(v)).toBeNull();
    v.dispatch({ selection: { anchor: 0, head: from } });
    expect(chip(v)).not.toBeNull();
  });

  it('draws chips where the core finds references, not where the syntax tree sees links', () => {
    // The syntax tree reads `[b]` as a link and the outer brackets as text; the core reads one
    // reference labelled « a [b] c ». A label holding a reference: the inner one counts.
    const v = make('[a [b] c](steno:note/5)\n\n[voir [Budget](steno:note/3)](steno:note/2)\n\n```\n[x](steno:note/1)\n```', 0);
    const chips = [...v.contentDOM.querySelectorAll<HTMLElement>('.cm-ref')];
    expect(chips.map((c) => c.getAttribute('data-ref'))).toEqual(['note/5', 'note/3']);
    expect(chips[0].querySelector('.cm-ref-title')?.textContent).toBe('a [b] c');
    expect(v.contentDOM.querySelector('.cm-link')).toBeNull();
  });

  it('opens on click and keeps the note on Mod-click', async () => {
    const h = host();
    const v = make(doc, doc.length, h);
    v.dispatch({ effects: setResolved.of([MEETING]) });
    mousedown(chip(v) as HTMLElement);
    expect(h.open).toHaveBeenCalledWith(MEETING);

    vi.mocked(h.open).mockClear();
    mousedown(chip(v) as HTMLElement, true);
    expect(h.open).not.toHaveBeenCalled();
    expect(v.state.selection.main.head).toBe(from + 1);
    await settle();
    expect(chip(v)).toBeNull();
    expect(firstLine(v)).toContain('steno:meeting/m1');
  });

  it('opens a chip of a line over 2,000 units by click and by Mod-Enter, a code span across the window edge or not', async () => {
    const head = 'Avant `ranger la cabane` ';
    const at = REFERENCE_SCAN + head.indexOf('cabane');
    const long = head + 'z'.repeat(at - head.length) + '[Ancien](steno:meeting/m1)' + ' puis `arroser` ' + 'w'.repeat(400);
    const h = host();
    const v = make(long, long.length, h);
    v.dispatch({ effects: setResolved.of([MEETING]) });
    mousedown(chip(v) as HTMLElement);
    expect(h.open).toHaveBeenCalledWith(MEETING);
    vi.mocked(h.open).mockClear();
    v.dispatch({ selection: { anchor: at + 1 } });
    await focus(v);
    const mac = /Mac/.test(navigator.platform);
    expect(runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'Enter', metaKey: mac, ctrlKey: !mac }), 'editor')).toBe(true);
    expect(h.open).toHaveBeenCalledWith(MEETING);
  });

  it('opens with Mod-Enter at the cursor', async () => {
    const h = host();
    const v = make(doc, from, h);
    v.dispatch({ effects: setResolved.of([MEETING]) });
    await focus(v);
    // CodeMirror's Mod follows `navigator.platform` (jsdom's is not a Mac's).
    const mac = /Mac/.test(navigator.platform);
    const modEnter = () =>
      runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'Enter', metaKey: mac, ctrlKey: !mac }), 'editor');
    expect(modEnter()).toBe(true);
    expect(h.open).toHaveBeenCalledWith(MEETING);

    vi.mocked(h.open).mockClear();
    v.dispatch({ selection: { anchor: doc.length } });
    // Elsewhere the key keeps its usual meaning (a new line below).
    modEnter();
    expect(h.open).not.toHaveBeenCalled();
    expect(v.state.doc.toString()).toBe(`${doc}\n`);
  });

  it('Mod-Enter on a task line opens a reference under the cursor, and ticks the box elsewhere on the line', async () => {
    const task = '- [ ] relire [Ancien](steno:meeting/m1) demain';
    const h = host();
    const v = make(task, task.indexOf('Ancien') + 1, h);
    v.dispatch({ effects: setResolved.of([MEETING]) });
    await focus(v);
    const mac = /Mac/.test(navigator.platform);
    const modEnter = () =>
      runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'Enter', metaKey: mac, ctrlKey: !mac }), 'editor');
    expect(modEnter()).toBe(true);
    expect(h.open).toHaveBeenCalledWith(MEETING);
    expect(v.state.doc.toString()).toBe(task);

    v.dispatch({ selection: { anchor: task.length } });
    expect(modEnter()).toBe(true);
    expect(v.state.doc.toString()).toBe(task.replace('[ ]', '[x]'));
  });

  it('resolves visible references in one call', async () => {
    vi.useFakeTimers();
    const refs = Array.from({ length: 30 }, (_, i) => `[Note ${i + 1}](steno:note/${i + 1})`);
    // The first one twice: asked once.
    const body = `${refs.join(' ')} ${refs[0]}`;
    const resolve = vi.fn(async (links: LinkRef[]) =>
      links.map((l) => resolved({ ...l, title: `Titre ${l.target}` })),
    );
    const v = make(body, 0, host({ resolve }));
    await vi.advanceTimersByTimeAsync(149);
    expect(resolve).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(resolve).toHaveBeenCalledTimes(1);
    const asked = resolve.mock.calls[0][0];
    expect(asked).toHaveLength(30);
    expect(new Set(asked.map((l) => l.target)).size).toBe(30);
    await vi.advanceTimersByTimeAsync(0);
    expect(v.contentDOM.querySelector('[data-ref="note/12"]')?.textContent).toContain('Titre 12');

    // Already resolved: a later change asks for nothing more.
    v.dispatch({ changes: { from: body.length, insert: ' fin' } });
    await vi.advanceTimersByTimeAsync(200);
    expect(resolve).toHaveBeenCalledTimes(1);
  });
});

describe('chips refresh', () => {
  const summary = (id: number): MemoSummary => ({
    id, title: 'Atelier du jeudi', first_line: 'Voir Ancien ici', excerpt: '', project_id: null, confidential: false,
    source: 'typed', tags: [], created_at: '2026-12-10T11:00:00+01:00', updated_at: '2026-12-10T11:20:00+01:00', revision: 1,
  });
  const emitMemos = (ev: MemosChanged) => {
    for (const f of events.get('steno://memos') ?? []) f(ev);
  };

  it("chips are not refreshed for the note's own body save, but are for another note's change", async () => {
    vi.useFakeTimers();
    const resolve = vi.fn(async (links: LinkRef[]) => links.map((l) => resolved({ ...l, title: 'Point budget Cygne' })));
    const target = document.createElement('div');
    document.body.appendChild(target);
    const c = mount(NoteEditor, {
      target,
      props: {
        value: 'Voir [Ancien](steno:meeting/m1) ici',
        label: 'Texte de la note',
        placeholder: 'Écrire…',
        onchange: () => {},
        onblur: () => {},
        references: { ...host({ resolve }), selfId: () => 1 },
      },
    });
    await vi.advanceTimersByTimeAsync(200);
    expect(resolve).toHaveBeenCalledTimes(1);
    // The note's own body save.
    emitMemos({ id: 1, change: 'body', memo: summary(1), write_id: null, links_changed: false });
    await vi.advanceTimersByTimeAsync(200);
    expect(resolve).toHaveBeenCalledTimes(1);
    // Another note changed (it may be a cited one): the chips ask again.
    emitMemos({ id: 2, change: 'meta', memo: summary(2), write_id: null, links_changed: false });
    await vi.advanceTimersByTimeAsync(200);
    expect(resolve).toHaveBeenCalledTimes(2);
    // Several notes changed at once.
    emitMemos({ id: null, change: 'meta', memo: null, write_id: null, links_changed: false });
    await vi.advanceTimersByTimeAsync(200);
    expect(resolve).toHaveBeenCalledTimes(3);
    await unmount(c);
  });
});

describe('reference routes and labels', () => {
  it('routes each kind', () => {
    const cases: [ResolvedLink, string | null][] = [
      [resolved({ kind: 'note', target: '4' }), '/notes/4'],
      [resolved({ kind: 'meeting', target: 'm1', meeting_id: 'm1' }), '/meetings/m1'],
      [resolved({ kind: 'extract', target: '7', meeting_id: 'm1', segment_id: 12 }), '/meetings/m1?tab=transcript&segment=12'],
      [resolved({ kind: 'extract', target: '8', meeting_id: 'm1' }), '/meetings/m1?tab=transcript'],
      [resolved({ kind: 'person', target: 'ines', person_key: 'inès garnier' }), '/people/in%C3%A8s%20garnier'],
      [resolved({ kind: 'project', target: '3' }), '/projects/3'],
      [resolved({ kind: 'action', target: 'm1/4', meeting_id: 'm1' }), '/meetings/m1?tab=report'],
      [resolved({ kind: 'decision', target: 'm1/5', meeting_id: 'm1' }), '/meetings/m1?tab=report'],
      [resolved({ kind: 'action', target: 'm1/6', meeting_id: 'm1', status: 'not_in_report' }), '/meetings/m1?tab=report'],
      [resolved({ kind: 'note', target: '9', status: 'deleted' }), null],
      [resolved({ kind: 'meeting', target: 'm2', status: 'deleted' }), null],
    ];
    for (const [r, want] of cases) expect(referenceRoute(r), `${r.kind}/${r.target}`).toBe(want);
  });

  it('memoFirstLine shows labels, not addresses', () => {
    expect(memoFirstLine('\n  Voir [Daily CYGNE](steno:meeting/m1) avec [Inès](steno:person/in%C3%A8s)\nsuite')).toBe(
      'Voir Daily CYGNE avec Inès',
    );
    // A web link reads as its label too (plain text, as the core's `plain_line`).
    expect(memoFirstLine('[a](https://exemple.org)')).toBe('a');
  });
});

describe('updateTitles', () => {
  const found = (r: LinkRef, title: string | null): ResolvedLink => ({
    kind: r.kind, target: r.target, status: 'found', title, date: null, meeting_id: null,
    segment_id: null, person_key: null, confidential: false,
  });

  it('never asks for people, escapes titles, and leaves labels already current', async () => {
    const doc = '[Ancien](steno:meeting/m1) [Inès](steno:person/ines) [Budget \\[v2\\]](steno:note/3) [Gone](steno:note/4)';
    const v = make(doc, 0);
    const resolve = vi.fn(async (links: LinkRef[]) =>
      links.map((r) => (r.target === '4' ? { ...found(r, null), status: 'deleted' as const } : found(r, r.target === '3' ? 'Budget [v2]' : 'Point budget Cygne'))));
    expect(await updateTitles(v, resolve)).toBe(1);
    expect(v.state.doc.toString()).toBe('[Point budget Cygne](steno:meeting/m1) [Inès](steno:person/ines) [Budget \\[v2\\]](steno:note/3) [Gone](steno:note/4)');
    expect(resolve.mock.calls.flatMap((c) => c[0]).map((r) => r.kind)).not.toContain('person');
  });

  it('resolves in batches of 500 and writes nothing when the text moved meanwhile', async () => {
    const doc = Array.from({ length: 501 }, (_, i) => `[a](steno:note/${i + 1})`).join(' ');
    const v = make(doc, 0);
    const sizes: number[] = [];
    const resolve = vi.fn(async (links: LinkRef[]) => {
      sizes.push(links.length);
      return links.map((r) => found(r, 'T'));
    });
    expect(await updateTitles(v, resolve)).toBe(501);
    expect(sizes).toEqual([500, 1]);
    const w = make('[a](steno:note/1)', 0);
    const slow = async (links: LinkRef[]) => {
      w.dispatch({ changes: { from: 0, insert: 'x ' } });
      return links.map((r) => found(r, 'T'));
    };
    expect(await updateTitles(w, slow)).toBeNull();
    expect(w.state.doc.toString()).toBe('x [a](steno:note/1)');
  });

  it('writes a title with a newline as one line', async () => {
    const v = make('[a](steno:note/1)', 0);
    expect(await updateTitles(v, async (links) => links.map((r) => found(r, 'Point\nbudget')))).toBe(1);
    expect(v.state.doc.toString()).toBe('[Point budget](steno:note/1)');
  });

  it('rejects when the titles cannot be read, and writes nothing', async () => {
    const v = make('[a](steno:note/1)', 0);
    await expect(updateTitles(v, async () => Promise.reject(new Error('hors ligne')))).rejects.toThrow('hors ligne');
    expect(v.state.doc.toString()).toBe('[a](steno:note/1)');
  });
});

describe('retitle', () => {
  const said = () => toasts.list.map((x) => `${x.kind ?? 'info'}:${x.text}`);
  afterEach(() => (toasts.list = []));

  it('shows an error toast when the update fails', async () => {
    await retitle(() => Promise.reject(new Error('hors ligne')));
    expect(said()).toEqual(['err:hors ligne']);
  });

  it('says what it did, and nothing when the text moved meanwhile', async () => {
    await retitle(async () => 0);
    await retitle(async () => 2);
    await retitle(async () => null);
    expect(said()).toHaveLength(2);
    expect(said()[0]).toContain('Aucun titre');
    expect(said()[1]).toContain('2');
  });
});

describe('citationNotice', () => {
  it('names three labels in guillemets, then an ellipsis', () => {
    expect(citationNotice([])).toBe('');
    expect(citationNotice(['A', 'B'])).toBe('Confidentielle : cite « A », « B »');
    expect(citationNotice(['A', 'B', 'C', 'D'])).toBe('Confidentielle : cite « A », « B », « C », …');
  });
});

describe('wikilinks of a linked folder', () => {
  const BUDGET = resolved({ kind: 'note', target: '7', title: 'Budget 2026 (révisé)' });
  const means = (known: Record<string, ResolvedLink>) => vi.fn(async (names: string[]) => names.map((n) => known[n] ?? null));
  const asked = async () => {
    await new Promise((r) => setTimeout(r, 200));
  };
  const texts = (v: EditorView) => [...v.contentDOM.querySelectorAll('.cm-ref')].map((c) => c.textContent);

  it('shows a chip with the text as typed for a name that means a note, and leaves the others as text', async () => {
    const doc = 'Voir [[Budget|le budget]], [[Budget]] et [[Inconnu]].\n\n`[[Budget]]`';
    const resolveWikilinks = means({ Budget: BUDGET });
    const v = make(doc, 0, host({ resolveWikilinks }));
    await asked();
    expect(resolveWikilinks.mock.calls).toEqual([[['Budget', 'Inconnu']]]);
    expect(texts(v)).toEqual(['le budget', 'Budget']);
    expect(chip(v)?.getAttribute('aria-label')).toBe('Note : le budget');
    expect(firstLine(v)).toBe('Voir le budget, Budget et [[Inconnu]].');
    expect(v.state.doc.toString()).toBe(doc);
  });

  it('opens the note on a press and with Mod-Enter; with Mod, shows the text for editing', async () => {
    const h = host({ resolveWikilinks: means({ Budget: BUDGET }) });
    const v = make('a [[Budget]] b', 0, h);
    await asked();
    mousedown(chip(v)!);
    expect(h.open).toHaveBeenCalledExactlyOnceWith(BUDGET);
    v.dispatch({ selection: { anchor: 5 } });
    runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, metaKey: false }), 'editor');
    v.dispatch({ selection: { anchor: 0 } });
    await focus(v);
    mousedown(chip(v)!, true);
    expect(v.state.selection.main.head).toBe(3);
    await settle();
    expect(chip(v)).toBeNull();
    expect(firstLine(v)).toBe('a [[Budget]] b');
  });

  it('asks again after a pass of the folder: a name that means nothing any more is text again', async () => {
    const known: Record<string, ResolvedLink> = { Budget: BUDGET };
    const resolveWikilinks = means(known);
    const v = make('[[Budget]] [[Recette]]', 0, host({ resolveWikilinks }));
    await asked();
    expect(texts(v)).toEqual(['Budget']);
    delete known.Budget;
    known.Recette = resolved({ kind: 'note', target: '8', title: 'Recette' });
    refreshWikilinks(v);
    await asked();
    expect(resolveWikilinks).toHaveBeenCalledTimes(2);
    expect(texts(v)).toEqual(['Recette']);
  });

  it('asks again at the next change while the note is not created, or after a failure', async () => {
    const answers = [null, Promise.reject(new Error('hors ligne')), [BUDGET]];
    answers.forEach((a) => a instanceof Promise && a.catch(() => {}));
    const resolveWikilinks = vi.fn(async () => (await answers.shift()) as ResolvedLink[] | null);
    const v = make('[[Budget]] ', 0, host({ resolveWikilinks }));
    for (const text of ['', 'x', 'y']) {
      if (text) v.dispatch({ changes: { from: v.state.doc.length, insert: text } });
      await asked();
    }
    expect(resolveWikilinks).toHaveBeenCalledTimes(3);
    expect(texts(v)).toEqual(['Budget']);
  });

  it('means nothing without a host for it, and never changes the labels « Mettre à jour les titres » writes', async () => {
    const v = make('[[Budget]] [a](steno:note/7)', 0);
    await asked();
    expect(texts(v)).toEqual(['a']);
    v.dispatch({ effects: setWikilinks.of([['Budget', { kind: 'note', target: '7' }]]) });
    expect(chipsIn(v.state, v.visibleRanges).map((c) => [c.label, c.typed])).toEqual([['Budget', 'Budget'], ['a', undefined]]);
    expect(await updateTitles(v, async (links) => links.map((r) => resolved({ ...r, title: 'Neuf' })))).toBe(1);
    expect(v.state.doc.toString()).toBe('[[Budget]] [Neuf](steno:note/7)');
  });
});
