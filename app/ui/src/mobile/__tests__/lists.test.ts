import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingSummary, MemoFilter, MemoSummary } from '../../lib/types';

const core = vi.hoisted(() => ({ memos: vi.fn(), meetings: vi.fn() }));
vi.mock('../../lib/api', () => ({ api: { listMemoSummaries: core.memos, listMeetings: core.meetings }, onEvent: () => () => {} }));
const { NoteList, matches, PAGE } = await import('../noteList.svelte');
const { MeetingList } = await import('../meetingList.svelte');

const memo = (id: number, more: Partial<MemoSummary> = {}): MemoSummary => ({
  id,
  title: `Note ${id}`,
  first_line: '',
  excerpt: '',
  project_id: null,
  confidential: false,
  source: 'user',
  tags: [],
  created_at: '2026-11-01T09:00:00Z',
  updated_at: new Date(Date.UTC(2026, 10, 26, 12) - id * 60_000).toISOString(),
  revision: 1,
  ...more,
});
/** The notes a core would answer, the most recent first. */
let notes: MemoSummary[] = [];
beforeEach(() => {
  notes = Array.from({ length: 120 }, (_, i) => memo(i + 1));
  core.memos.mockReset().mockImplementation(async (f: MemoFilter & { limit: number }) => {
    const rows = notes.filter((m) => matches(m, f) && !m.pinned_at && (!f.after || m.updated_at < f.after.updated_at));
    const memos = rows.slice(0, f.limit);
    const last = memos.at(-1);
    return { memos, next: rows.length > f.limit && last ? { updated_at: last.updated_at, id: last.id } : null, total: rows.length, ...(f.after ? {} : { pinned: notes.filter((m) => m.pinned_at) }) };
  });
});

describe('the notes list', () => {
  it('reads one page, then the next ones as the end comes near', async () => {
    const list = new NoteList();
    await list.load();
    expect(list.notes).toHaveLength(PAGE);
    // The end of the list is seen twice before the page is there: read once.
    await Promise.all([list.next(), list.next()]);
    expect(core.memos).toHaveBeenCalledTimes(2);
    expect(list.notes.map((m) => m.id)).toEqual(notes.slice(0, 2 * PAGE).map((m) => m.id));
    await list.next();
    expect([list.notes.length, list.more]).toEqual([120, false]);
    await list.next();
    expect(core.memos).toHaveBeenCalledTimes(3);
  });

  it('keeps its length when it is read again, and starts over under another filter', async () => {
    const list = new NoteList();
    await list.load();
    await list.next();
    await list.load();
    expect(list.notes).toHaveLength(2 * PAGE);
    notes[3].tags = ['idée'];
    await list.load({ tag: 'Idée' });
    expect(list.notes.map((m) => m.id)).toEqual([4]);
  });

  it('is patched by a change, without reading the core again', async () => {
    const list = new NoteList();
    await list.load();
    const written = memo(30, { title: 'Réécrite', updated_at: '2026-11-26T13:00:00.000Z', revision: 2 });
    list.changed({ id: 30, change: 'meta', memo: written, write_id: null, links_changed: false });
    expect(list.notes[0].title).toBe('Réécrite');
    list.changed({ id: 2, change: 'deleted', memo: null, write_id: null, links_changed: false });
    expect(list.notes.some((m) => m.id === 2)).toBe(false);
    expect(core.memos).toHaveBeenCalledTimes(1);
  });

  it('is read again when a pinned note changes', async () => {
    vi.useFakeTimers();
    const list = new NoteList();
    await list.load();
    list.changed({ id: 5, change: 'meta', memo: memo(5, { pinned_at: '2026-11-26T13:00:00Z' }), write_id: null, links_changed: false });
    list.changed({ id: 6, change: 'meta', memo: memo(6, { pinned_at: '2026-11-26T13:00:00Z' }), write_id: null, links_changed: false });
    await vi.advanceTimersByTimeAsync(400);
    expect(core.memos).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
  });

  it('an answer that comes after another filter was chosen is dropped', async () => {
    let late: (v: unknown) => void = () => {};
    core.memos.mockImplementationOnce(() => new Promise((r) => (late = r)));
    const list = new NoteList();
    const first = list.load();
    await list.load({ tag: 'aucune' });
    late({ memos: notes, next: null, total: 120, pinned: [] });
    await first;
    expect(list.notes).toEqual([]);
  });
});

describe('the meetings list', () => {
  const held = Array.from({ length: 130 }, (_, i) => ({ id: `m${i}`, started_at: '2026-11-26T09:00:00Z' }) as MeetingSummary);
  beforeEach(() => {
    core.meetings.mockReset().mockImplementation(async (f: { limit: number; offset?: number }) => held.slice(f.offset ?? 0, (f.offset ?? 0) + f.limit));
  });

  it('reads page after page, never twice the same meeting, and leaves out the planned ones', async () => {
    const list = new MeetingList();
    await list.load();
    await Promise.all([list.next(), list.next()]);
    await list.next();
    expect(list.meetings.map((m) => m.id)).toEqual(held.map((m) => m.id));
    expect(list.more).toBe(false);
    expect(core.meetings.mock.calls.every(([f]) => f.planned === false)).toBe(true);
  });
});
