// Tests for note editor tools (#1174): find/replace skipping `steno:` addresses, heading outline,
// word & character count, and 500,000-character performance budgets (#1111).
import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import {
  countWordsAndChars,
  extractHeadings,
  findNoteMatches,
  noteFindExtension,
  replaceAllNoteMatches,
} from '../editor/noteTools';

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

  it('replaces all matches in one undoable step without rewriting reference addresses', () => {
    const host = document.createElement('div');
    const doc = 'Point Phare : voir [Phare](steno:meeting/phare-7) et phare.';
    const view = new EditorView({
      state: EditorState.create({ doc, extensions: [history(), noteFindExtension()] }),
      parent: host,
    });
    try {
      const matches = findNoteMatches(doc, 'phare', { matchCase: false });
      expect(replaceAllNoteMatches(view, matches, 'Fanal')).toBe(3);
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
});
