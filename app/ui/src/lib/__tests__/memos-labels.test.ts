import { describe, expect, it } from 'vitest';
import { memoExcerpt, memoFirstLine, memoHitLabel, memoLabel, memoListLabel } from '../memos';

// The labels of a note in a list, read from its summary (`MemoSummary`): no body (#1111).

const created_at = '2026-12-15T10:00:00+01:00';

describe('memoLabel on a summary', () => {
  it('is the title, else the first line, else the long date', () => {
    expect(memoLabel({ title: 'Courses', first_line: 'Point budget', created_at }, 'fr')).toBe('Courses');
    expect(memoLabel({ title: '', first_line: 'Point budget', created_at }, 'fr')).toBe('Point budget');
    expect(memoLabel({ title: '  ', first_line: '  ', created_at }, 'fr')).toBe('15 décembre 2026');
    expect(memoLabel({ title: '', first_line: '', created_at }, 'en')).toBe('15 December 2026');
    const first = '2026-12-01T09:00:00Z';
    expect(memoLabel({ title: '', first_line: '', created_at: first }, 'fr')).toBe('1er décembre 2026');
    expect(memoLabel({ title: '', first_line: '', created_at: first }, 'en')).toBe('1 December 2026');
  });
});

describe('memoListLabel on a summary', () => {
  it('never gives the first line of an untitled confidential note', () => {
    const base = { first_line: 'secret', confidential: true, created_at };
    expect(memoListLabel({ ...base, title: '' }, 'fr')).toBe('Note confidentielle');
    expect(memoListLabel({ ...base, title: 'Plan' }, 'fr')).toBe('Plan');
    expect(memoListLabel({ ...base, confidential: false, title: '' }, 'fr')).toBe('secret');
  });
});

describe('memoExcerpt on a summary', () => {
  it('is the first line when the note has a title', () => {
    expect(memoExcerpt({ title: 'T', first_line: 'Budget validé', excerpt: 'x', confidential: false })).toBe('Budget validé');
  });
  it('is the second line when the first one is the label', () => {
    expect(memoExcerpt({ title: '', first_line: 'a', excerpt: 'Suite', confidential: false })).toBe('Suite');
    expect(memoExcerpt({ title: '', first_line: 'seule', excerpt: '', confidential: false })).toBe('');
  });
  it('shows the line as the core gives it, plain text already: not read a second time', () => {
    // The core read `\*astérisque\*`, `snake_case` and `2 * 3` as typed (plain_line).
    const first_line = 'Un *astérisque* gardé, snake_case et 2 * 3';
    expect(memoExcerpt({ title: 'T', first_line, excerpt: '', confidential: false })).toBe(first_line);
  });
  it('is cut at max with an ellipsis', () => {
    expect(memoExcerpt({ title: 'T', first_line: 'x'.repeat(100), excerpt: '', confidential: false }, 80)).toBe('x'.repeat(80) + '…');
  });
  it('is empty when confidential', () => {
    expect(memoExcerpt({ title: 'T', first_line: 'secret', excerpt: 'plus', confidential: true })).toBe('');
    expect(memoExcerpt({ title: '', first_line: 'secret', excerpt: 'plus', confidential: true })).toBe('');
  });
});

describe('memoFirstLine', () => {
  it('reads a body: the first line with text, as plain text', () => {
    expect(memoFirstLine('\n  \nÀ dire à Inès\nsuite')).toBe('À dire à Inès');
    expect(memoFirstLine('Voir [Daily CYGNE](steno:meeting/m1)')).toBe('Voir Daily CYGNE');
    expect(memoFirstLine('---\n# **test** bonjour')).toBe('test bonjour');
    expect(memoFirstLine('')).toBe('');
  });
});

describe('memoHitLabel', () => {
  it('names a hit by its title, else its excerpt without the ellipsis, else its date', () => {
    expect(memoHitLabel({ title: 'Plan', snippet: '… suite', started_at: created_at }, 'fr')).toBe('Plan');
    expect(memoHitLabel({ title: null, snippet: '… Point budget\nsuite', started_at: created_at }, 'fr')).toBe('Point budget');
    expect(memoHitLabel({ title: null, snippet: '', started_at: created_at }, 'fr')).toBe('15 décembre 2026');
  });
});
