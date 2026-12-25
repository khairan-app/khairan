import { describe, expect, it, vi } from 'vitest';
import { MemoReads } from '../memoReads';
import type { MemoSummary, MemosChanged } from '../types';
import { createDayGroup } from '../../routes/notes/dayGroup.svelte';

// What each change of a note does to the notes of the day in « Notes » (#1178): patched in place,
// or the line and its rows read again. Never the list itself.

const mocks = vi.hoisted(() => ({ listDayNotes: vi.fn() }));
vi.mock('../api', () => ({ isTauri: false, api: mocks, onEvent: () => () => {}, onResync: () => () => {} }));

const note = (id: number, day: string, extra: Partial<MemoSummary> = {}): MemoSummary => ({
  id, day, title: `Carnet ${id}`, first_line: 'Point', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: `${day}T09:00:00+01:00`, updated_at: `${day}T09:00:00+01:00`, revision: 1, ...extra,
});
const event = (change: MemosChanged['change'], memo: MemoSummary | null, id = memo!.id): MemosChanged => ({ id, change, memo, write_id: null, links_changed: false });

/** A closed group of two notes, the latest of 14 December; `keep` refuses the confidential ones. */
async function group() {
  mocks.listDayNotes.mockResolvedValue({ memos: [note(2, '2026-12-14')], next: '2026-12-14', total: 2 });
  const g = createDayGroup(new MemoReads(), (m) => !m.confidential);
  g.show(await g.fetch({ groupDayNotes: true }));
  return g;
}

describe('the group of the notes of the day', () => {
  it('asks for its head alone while closed, and nothing for a list that is not grouped', async () => {
    const g = await group();
    expect(mocks.listDayNotes).toHaveBeenLastCalledWith({ groupDayNotes: true }, undefined, 1);
    expect([g.total, g.latest, g.rows.length]).toEqual([2, '2026-12-14', 0]);
    mocks.listDayNotes.mockClear();
    expect(await g.fetch({ query: 'point' })).toBeNull();
    expect(mocks.listDayNotes).not.toHaveBeenCalled();
  });

  it('is read again for the first line of a new day, not for a save of an older one', async () => {
    const g = await group();
    expect(g.changed(event('body', note(3, '2026-12-15')))).toBe(true);
    expect(g.changed(event('body', note(1, '2026-12-10')))).toBe(false);
    expect(g.changed(event('body', note(2, '2026-12-14')))).toBe(false);
  });

  it('is read again when a note of the day is renamed out of sight, moved or deleted', async () => {
    const g = await group();
    expect(g.changed(event('meta', note(1, '2026-12-10')))).toBe(true);
    expect(g.changed(event('deleted', null, 1))).toBe(true);
    // An ordinary note's change is none of its business.
    expect(g.changed(event('meta', note(7, '2026-12-10', { day: undefined })))).toBe(false);
  });

  it('patches a row on screen at once, and takes one that left the filter away', async () => {
    const g = await group();
    mocks.listDayNotes.mockResolvedValue({ memos: [note(2, '2026-12-14'), note(1, '2026-12-10')], next: null, total: 2 });
    await g.setOpen(true, () => {});
    expect(g.changed(event('meta', note(1, '2026-12-10', { title: 'Bilan' })))).toBe(false);
    expect(g.rows.map((m) => m.title)).toEqual(['Carnet 2', 'Bilan']);
    expect(g.changed(event('meta', note(1, '2026-12-10', { confidential: true })))).toBe(true);
    expect(g.rows.map((m) => m.id)).toEqual([2]);
    await g.setOpen(false, () => {});
  });
});
