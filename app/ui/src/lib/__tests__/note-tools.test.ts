// Tests for note editor tools (#1174): find/replace skipping `steno:` addresses, heading outline,
// word & character count, and 500,000-character performance budgets (#1111).
import { describe, expect, it } from 'vitest';
import { EditorState, Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import {
  countComplexFallback,
  countWordsAndChars,
  extractHeadings,
  findNoteMatches,
  foldCase,
  noteFindExtension,
  noteFindShortcut,
  planNoteReplacements,
  replaceAllNoteMatches,
} from '../editor/noteTools';
import { scanFileReferences, scanReferences } from '../references';

/** `doc` with every match of `query` replaced by `replacement` (as Replace all), and how many were skipped. */
function replaceIn(doc: string, query: string, replacement: string, matchCase = false) {
  const matches = findNoteMatches(doc, query, { matchCase });
  const { changes, skipped } = planNoteReplacements(Text.of(doc.split('\n')), matches, replacement);
  const next = EditorState.create({ doc }).update({ changes }).state.doc.toString();
  return { next, skipped, found: matches.length };
}

describe('noteTools (#1174)', () => {
  it('finds matches in text and reference labels while never matching or rewriting steno: addresses', () => {
    const doc = 'Projet Phare avec [Phare](steno:meeting/phare-7) et ![Schema](steno:file/42) pour phare.';
    const matches = findNoteMatches(doc, 'phare', { matchCase: false });
    // Matches: "Phare" (text), "Phare" (label inside [Phare](steno:...)), "phare" (end).
    // NEVER matches "phare" inside `(steno:project/phare-7)`!
    expect(matches).toHaveLength(3);
    expect(matches.map((m) => doc.slice(m.from, m.to))).toEqual(['Phare', 'Phare', 'phare']);
    expect(matches[1].inReferenceLabel).toBe(true);

    // Case-sensitive search skips lowercase "phare".
    const cs = findNoteMatches(doc, 'Phare', { matchCase: true });
    expect(cs).toHaveLength(2);

    // Searching for "steno" matches nothing because it only occurs inside protected addresses.
    expect(findNoteMatches(doc, 'steno', { matchCase: false })).toEqual([]);
  });

  it('leaves the address of what is still on another device as it is', () => {
    const uid = '0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f';
    const doc = `Note 0191 : ![Plan](steno:file/~${uid}), [Atelier](steno:note/~${uid}) et [Point](steno:meeting/~${uid}).`;
    expect(replaceIn(doc, '0191', '2026')).toEqual({ next: doc.replace('Note 0191', 'Note 2026'), skipped: 0, found: 1 });
    expect(replaceIn(doc, 'note', 'Fiche')).toEqual({ next: doc.replace('Note 0191', 'Fiche 0191'), skipped: 0, found: 1 });
    expect(replaceIn(doc, 'plan', 'Croquis').next).toBe(doc.replace('![Plan]', '![Croquis]'));
  });

  it('replaces all matches in one undoable step without rewriting reference addresses', () => {
    const host = document.createElement('div');
    const doc = 'Point Phare : voir [Phare](steno:meeting/phare-7) et phare.';
    const view = new EditorView({
      state: EditorState.create({ doc, extensions: [history(), noteFindExtension()] }),
      parent: host,
    });
    try {
      const matches = findNoteMatches(doc, 'phare', { matchCase: false });
      expect(replaceAllNoteMatches(view, matches, 'Fanal')).toEqual({ replaced: 3, skipped: 0 });
      expect(view.state.doc.toString()).toBe('Point Fanal : voir [Fanal](steno:meeting/phare-7) et Fanal.');

      // One Undo reverts all three replacements at once.
      undo(view);
      expect(view.state.doc.toString()).toBe(doc);
    } finally {
      view.destroy();
    }
  });

  it('extracts ATX headings while skipping fenced code blocks and cleaning links', () => {
    const doc = [
      '# Introduction',
      'Texte.',
      '```bash',
      '# Ce commentaire n est pas un titre',
      '```',
      '## Suivi [Projet Phare](steno:project/7) ##',
      '~~~',
      '## Non plus',
      '~~~',
      '### Détails **importants**',
    ].join('\n');

    const headings = extractHeadings(doc);
    expect(headings.map((h) => ({ level: h.level, text: h.text }))).toEqual([
      { level: 1, text: 'Introduction' },
      { level: 2, text: 'Suivi Projet Phare' },
      { level: 3, text: 'Détails importants' },
    ]);
    expect(doc.slice(headings[1].from, headings[1].from + 8)).toBe('## Suivi');
  });

  it('counts words and characters without counting hidden steno: addresses', () => {
    expect(countWordsAndChars('')).toEqual({ words: 0, chars: 0 });
    expect(countWordsAndChars('Bonjour tout le monde !')).toEqual({ words: 4, chars: 23 });
    expect(countWordsAndChars('Voir [Projet Phare](steno:project/42) demain.')).toEqual({
      words: 4,
      chars: 'Voir [Projet Phare demain.'.length,
    });
  });

  it('stays within budget on a 500,000-character note (#1111, #1174)', () => {
    const chunk = '## Section budget\nValidation du budget annuel sur [Projet Phare](steno:project/7) avec détails.\n';
    const big = chunk.repeat(Math.ceil(500_000 / chunk.length));
    expect(big.length).toBeGreaterThanOrEqual(500_000);

    const t0 = performance.now();
    const matches = findNoteMatches(big, 'budget', { matchCase: false });
    const tFind = performance.now() - t0;

    const t1 = performance.now();
    const headings = extractHeadings(big);
    const tOutline = performance.now() - t1;

    const t2 = performance.now();
    const stats = countWordsAndChars(big);
    const tCount = performance.now() - t2;

    expect(matches.length).toBeGreaterThan(5_000);
    expect(headings.length).toBeGreaterThan(2_500);
    expect(stats.words).toBeGreaterThan(30_000);
    // Generous CI ceilings (typically < 15 ms each locally).
    expect(tFind).toBeLessThan(250);
    expect(tOutline).toBeLessThan(250);
    expect(tCount).toBeLessThan(250);
  });

  it('keeps positions after characters whose lower case is longer (İ), so Replace rewrites the found text', () => {
    const doc = 'İzmir : foo bar';
    const [m] = findNoteMatches(doc, 'foo');
    expect(doc.slice(m.from, m.to)).toBe('foo');
    expect(replaceIn(doc, 'foo', 'baz').next).toBe('İzmir : baz bar');
    // `İ` still matches a plain `i`, as before; the fold never changes the length.
    expect(findNoteMatches(doc, 'izmir').map((x) => doc.slice(x.from, x.to))).toEqual(['İzmir']);
    expect(findNoteMatches('Kayıt İSTANBUL et istanbul', 'İstanbul').map((x) => [x.from, x.to])).toEqual([[6, 14], [18, 26]]);
    expect(foldCase('İİ ẞ Ω 👍').length).toBe('İİ ẞ Ω 👍'.length);

    // ß, emoji (surrogate pairs) and accents keep their offsets; accents still matter.
    const mixed = 'Größe 👍🏽 straße ẞ foo café';
    expect(replaceIn(mixed, 'FOO', 'bar').next).toBe('Größe 👍🏽 straße ẞ bar café');
    expect(findNoteMatches(mixed, 'ß').map((x) => mixed.slice(x.from, x.to))).toEqual(['ß', 'ß', 'ẞ']);
    expect(findNoteMatches(mixed, 'cafe')).toEqual([]);
    expect(findNoteMatches(mixed, 'strasse')).toEqual([]);
  });

  it('never matches the opening bracket of a reference and escapes or refuses replacements that would break one', () => {
    // The `[` / `![` of a reference is protected like its address.
    const doc = 'Voir [Alice](steno:person/alice), ![Schéma](steno:file/42) et [brouillon]';
    expect(replaceIn(doc, '[', '').next).toBe('Voir [Alice](steno:person/alice), ![Schéma](steno:file/42) et brouillon]');
    expect(replaceIn(doc, '!', '?').next).toBe(doc);
    expect(replaceIn(doc, ' [Al', 'X').found).toBe(0);

    // Inside a label, `\\`, `[` and `]` are escaped: the label still reads back as typed.
    const ref = 'Avec [Alice](steno:person/alice).';
    for (const replacement of ['Alice\\', '[Alice]', 'A]l[i\\ce']) {
      const { next, skipped } = replaceIn(ref, 'Alice', replacement);
      expect(skipped).toBe(0);
      const refs = scanReferences(next);
      expect(refs).toHaveLength(1);
      expect(refs[0].label).toBe(replacement);
      expect(refs[0].ref).toEqual({ kind: 'person', target: 'alice' });
    }
    const file = replaceIn('![Schéma](steno:file/42)', 'Schéma', 'Plan [v2]\\');
    expect(scanFileReferences(file.next).map((r) => [r.label, r.fileId, r.embed])).toEqual([['Plan [v2]\\', 42, true]]);

    // A label too long, a line break or a backtick in a label: refused, the reference stays.
    expect(replaceIn(ref, 'Alice', 'x'.repeat(1_001))).toMatchObject({ next: ref, skipped: 1 });
    expect(replaceIn(ref, 'Alice', 'A\nB')).toMatchObject({ next: ref, skipped: 1 });
    expect(replaceIn(ref, 'Alice', 'A`B')).toMatchObject({ next: ref, skipped: 1 });

    // Right before a reference: a trailing backslash would escape its `[`, a `!` would embed it.
    const before = 'foo[Alice](steno:person/alice) foo';
    expect(replaceIn(before, 'foo', 'x\\')).toMatchObject({ next: 'foo[Alice](steno:person/alice) x\\', skipped: 1 });
    expect(replaceIn(before, 'foo', '!')).toMatchObject({ next: 'foo[Alice](steno:person/alice) !', skipped: 1 });
    expect(replaceIn(before, 'foo', 'bar')).toMatchObject({ next: 'bar[Alice](steno:person/alice) bar', skipped: 0 });
    // Removing both backslashes of an escaped backslash keeps the reference: checked together.
    expect(replaceIn('\\\\[Alice](steno:person/alice)', '\\', '')).toMatchObject({ next: '[Alice](steno:person/alice)', skipped: 0 });
    // Removing only the escaping one would not.
    expect(replaceIn('a\\\\[Alice](steno:person/alice)', 'a\\', '')).toMatchObject({ next: 'a\\\\[Alice](steno:person/alice)', skipped: 1 });
  });

  it('uses ⌘F (⌥⌘F to replace) on macOS and Ctrl+F / Ctrl+H elsewhere, leaving Ctrl+F and Ctrl+H to the editor on macOS', () => {
    const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
    expect(noteFindShortcut(key('f', { metaKey: true }), true)).toBe('find');
    expect(noteFindShortcut(key('ƒ', { metaKey: true, altKey: true, code: 'KeyF' }), true)).toBe('replace');
    expect(noteFindShortcut(key('f', { ctrlKey: true }), true)).toBeNull();
    expect(noteFindShortcut(key('h', { ctrlKey: true }), true)).toBeNull();
    expect(noteFindShortcut(key('h', { metaKey: true }), true)).toBeNull();
    expect(noteFindShortcut(key('F', { metaKey: true, shiftKey: true }), true)).toBeNull();

    expect(noteFindShortcut(key('f', { ctrlKey: true }), false)).toBe('find');
    expect(noteFindShortcut(key('f', { ctrlKey: true, altKey: true }), false)).toBe('replace');
    expect(noteFindShortcut(key('h', { ctrlKey: true }), false)).toBe('replace');
    expect(noteFindShortcut(key('f', { metaKey: true }), false)).toBeNull();
    expect(noteFindShortcut(key('f'), false)).toBeNull();
  });

  it('counts what the user sees: emoji and combining accents as one character, words in scripts without spaces', () => {
    expect(countWordsAndChars('👍')).toEqual({ words: 0, chars: 1 });
    expect(countWordsAndChars('Super 👍🏽 !')).toEqual({ words: 1, chars: 9 });
    expect(countWordsAndChars('famille 👨‍👩‍👧')).toEqual({ words: 1, chars: 9 });
    // `é` written as e + U+0301: one character, and the word is not cut there.
    expect(countWordsAndChars('résumé final')).toEqual({ words: 2, chars: 12 });
    expect(countWordsAndChars('résumé final')).toEqual({ words: 2, chars: 12 });
    const cjk = countWordsAndChars('我们明天开会。');
    expect(cjk.chars).toBe(7);
    expect(cjk.words).toBeGreaterThan(1);
    // Mixed with links: the hidden address still does not count.
    expect(countWordsAndChars('Voir [Équipe 🚀](steno:project/42) demain.')).toEqual({ words: 3, chars: 'Voir [Équipe 🚀 demain.'.length - 1 });

    // Without `Intl.Segmenter`, the fallback gives the same answers on these.
    expect(countComplexFallback('👍🏽')).toEqual({ words: 0, chars: 1 });
    expect(countComplexFallback('👨‍👩‍👧')).toEqual({ words: 0, chars: 1 });
    expect(countComplexFallback('résumé')).toEqual({ words: 1, chars: 6 });
    expect(countComplexFallback('我们明天开会。')).toEqual({ words: 6, chars: 7 });
  });

  it('counts a 1 MiB note mixing languages and emoji within budget', () => {
    const chunk =
      'Réunion du comité : le budget est validé 👍 avec [Équipe Cygne](steno:project/7).\n' +
      '会议记录：我们明天开会。 Prochaine étape — résumé à envoyer.\n';
    const big = chunk.repeat(Math.ceil(1_048_576 / chunk.length));
    const t0 = performance.now();
    const stats = countWordsAndChars(big);
    const ms = performance.now() - t0;
    expect(stats.words).toBeGreaterThan(100_000);
    // Generous CI ceiling: only the tokens holding emoji, CJK or combining marks are segmented.
    expect(ms).toBeLessThan(1_000);
  });

  it('caps the matches it returns when asked (the find bar counter on a huge note)', () => {
    const big = 'e '.repeat(300_000);
    const t0 = performance.now();
    const capped = findNoteMatches(big, 'e', { limit: 5_000 });
    const ms = performance.now() - t0;
    expect(capped).toHaveLength(5_000);
    expect(ms).toBeLessThan(250);
    expect(findNoteMatches(big, 'e')).toHaveLength(300_000);
  });
});
