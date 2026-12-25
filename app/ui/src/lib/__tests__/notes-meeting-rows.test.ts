// The notes and the notes taken in meetings, merged in the « Notes » list (#1297): two lists read
// by pages, shown as one. A row never appears above one not loaded yet, nor is missing between two
// pages.
import { describe, expect, it } from 'vitest';
import { mergeRows, type ListRow } from '../../routes/notes/meetingRows.svelte';
import type { MeetingNoteSummary, MemoSort, MemoSummary } from '../types';

const memo = (id: number, title: string, at: string, created = at): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [], created_at: created, updated_at: at, revision: 1, folder_id: null,
});
const meeting = (id: string, title: string, at: string, started = at): MeetingNoteSummary => ({
  meeting_id: id, title: title || null, started_at: started, project_id: null, confidential: false, first_line: 'ligne', updated_at: at,
});
const name = (r: ListRow) => ('memo' in r ? `n${r.memo.id}` : r.meeting.meeting_id);
const day = (d: number, hour = '09') => `2026-03-${String(d).padStart(2, '0')}T${hour}:00:00+01:00`;

/** Each list as its command gives it in the order, with equal dates and titles across the two. */
const CASES: Record<MemoSort, { memos: MemoSummary[]; meetings: MeetingNoteSummary[]; expected: string[] }> = {
  updated: {
    memos: [memo(9, 'a', day(20)), memo(8, 'b', day(18)), memo(7, 'c', day(15)), memo(6, 'd', '2026-03-10T08:00:00Z'), memo(5, 'e', day(2))],
    meetings: [meeting('r1', 'x', day(19)), meeting('r2', 'y', day(18)), meeting('r3', 'z', day(17)), meeting('r4', 'w', day(16)), meeting('r5', 'v', day(10)), meeting('r6', 'u', day(1))],
    expected: ['n9', 'r1', 'n8', 'r2', 'r3', 'r4', 'n7', 'n6', 'r5', 'n5', 'r6'],
  },
  created: {
    // Changed lately, but created before: only `created_at` and the meeting's start count.
    memos: [memo(9, 'a', day(28), day(20)), memo(8, 'b', day(28), day(18)), memo(7, 'c', day(28), day(5))],
    meetings: [meeting('r1', 'x', day(1), day(20)), meeting('r2', 'y', day(1), day(12)), meeting('r3', 'z', day(1), day(11)), meeting('r4', 'w', day(1), day(5))],
    expected: ['n9', 'r1', 'n8', 'r2', 'r3', 'n7', 'r4'],
  },
  title: {
    memos: [
      { ...memo(1, '', day(1)), first_line: 'Atelier' },
      memo(2, 'Écluse', day(1)),
      memo(3, 'écluse', day(1)),
      // Neither a title nor text: « Note du … », as the core keys it.
      memo(4, '', day(1)),
      memo(5, 'Zèbre', day(1)),
    ],
    meetings: [meeting('untitled', '', day(1)), meeting('r1', 'Atelier', day(1)), meeting('r2', 'Bilan', day(1)), meeting('r3', 'Ecluse', day(1)), meeting('r4', 'Ordre', day(1))],
    expected: ['untitled', 'n1', 'r1', 'r2', 'n2', 'n3', 'r3', 'n4', 'r4', 'n5'],
  },
};

describe('mergeRows', () => {
  for (const [sort, { memos, meetings, expected }] of Object.entries(CASES) as [MemoSort, (typeof CASES)[MemoSort]][]) {
    for (const [memoPage, meetingPage] of [[1, 1], [2, 3], [3, 2], [50, 2], [2, 50], [50, 50]]) {
      it(`${sort}: pages of ${memoPage} notes and ${meetingPage} meetings`, () => {
        let a = memoPage;
        let b = meetingPage;
        for (let step = 0; ; step++) {
          const { rows, wait } = mergeRows(memos.slice(0, a), a < memos.length, meetings.slice(0, b), b < meetings.length, sort);
          // What is shown is the start of the whole list: nothing missing, nothing early.
          expect(rows.map(name)).toEqual(expected.slice(0, rows.length));
          if (wait === null) {
            expect(rows.map(name)).toEqual(expected);
            break;
          }
          if (wait === 'memos') a += memoPage;
          else b += meetingPage;
          expect(step).toBeLessThan(30);
        }
      });
    }
  }

  it('is the list of the notes alone when there is no meeting', () => {
    const { memos } = CASES.updated;
    const out = mergeRows(memos.slice(0, 2), true, [], false, 'updated');
    expect([out.rows.map(name), out.wait]).toEqual([['n9', 'n8'], 'memos']);
  });
});
