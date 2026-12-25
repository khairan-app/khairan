// The notes taken in meetings in the « Notes » list (#1297): one read-only row per meeting, read by
// pages from the core and merged here with the notes' own pages. The notes keep their command and
// cursor; both lists come already sorted, and `mergeRows` only interleaves them.
import { api } from '../../lib/api';
import { linkKey } from '../../lib/editor/linkMatch';
import type { MeetingNoteCursor, MeetingNoteSummary, MemoFilter, MemoSort, MemoSummary } from '../../lib/types';

export type ListRow = { memo: MemoSummary } | { meeting: MeetingNoteSummary };

/** By code point, as SQLite and Rust order the keys (`<` compares UTF-16 units). */
function compare(a: string, b: string): number {
  const x = [...a];
  const y = [...b];
  for (let i = 0; i < x.length && i < y.length; i++) {
    const d = x[i].codePointAt(0)! - y[i].codePointAt(0)!;
    if (d) return d;
  }
  return x.length - y.length;
}

const seconds = (date: string) => Math.floor(Date.parse(date) / 1000);

/** A note's `title_key`, as the core writes it (`memo_title_key`): its title, else its first line, else its date in both languages. */
function memoTitleKey(m: MemoSummary): string {
  const shown = m.title.trim() || m.first_line.trim();
  if (shown) return linkKey(shown);
  const [date, time] = [m.created_at.slice(0, 10), m.created_at.slice(11, 16)];
  return linkKey(`Note du ${date.split('-').reverse().join('/')} ${time} Note of ${date} ${time}`);
}

/** Whether the meeting's row goes above the note's; on a tie the note comes first. */
function meetingFirst(r: MeetingNoteSummary, m: MemoSummary, sort: MemoSort): boolean {
  if (sort === 'title') return compare(linkKey((r.title ?? '').trim()), memoTitleKey(m)) < 0;
  return sort === 'created' ? seconds(r.started_at) > seconds(m.created_at) : seconds(r.updated_at) > seconds(m.updated_at);
}

/**
 * The two sorted lists as one. It stops where one of them ends with more to read: what comes next
 * could be either. `wait`: the list whose next page is needed to go on, `null` once all is shown.
 */
export function mergeRows(
  memos: readonly MemoSummary[],
  moreMemos: boolean,
  meetings: readonly MeetingNoteSummary[],
  moreMeetings: boolean,
  sort: MemoSort,
): { rows: ListRow[]; wait: 'memos' | 'meetings' | null } {
  const rows: ListRow[] = [];
  let i = 0;
  let j = 0;
  while (i < memos.length || j < meetings.length) {
    const m = memos[i];
    const r = meetings[j];
    if (!m && moreMemos) break;
    if (!r && moreMeetings) break;
    if (!m || (r && meetingFirst(r, m, sort))) rows.push({ meeting: meetings[j++] });
    else rows.push({ memo: memos[i++] });
  }
  return { rows, wait: i === memos.length && moreMemos ? 'memos' : j === meetings.length && moreMeetings ? 'meetings' : null };
}

/** Rows asked for at a time, as the notes. */
const PAGE = 50;
/** The core's largest page. */
const MAX = 200;

/** What a read gave, applied by `show` together with the notes' page. */
export type MeetingRowsRead = { filter: MemoFilter; meetings: MeetingNoteSummary[]; next: MeetingNoteCursor | null; total: number };

export function createMeetingRows() {
  let rows = $state.raw<MeetingNoteSummary[]>([]);
  let next = $state.raw<MeetingNoteCursor | null>(null);
  let total = 0;
  /** The filter of what is shown; `null` when no meeting row is to be shown. */
  let filter: MemoFilter | null = null;
  /** A newer read replaces an older one in flight. */
  let seq = 0;
  let paging: Promise<void> | null = null;

  /**
   * Reads the rows of the list `f` (`null`: none). Read again under the same filter, as many rows
   * as were shown come back, so the list does not shrink under the reader. A search has no next
   * page: it asks for the most, as many as the notes' own search gives.
   */
  async function fetch(f: MemoFilter | null): Promise<MeetingRowsRead | null> {
    // A folder or a tag is about notes only.
    if (!f || f.folderId !== undefined || f.tag) return null;
    const wanted = f.query ? MAX : filter && JSON.stringify(filter) === JSON.stringify(f) ? Math.max(rows.length, PAGE) : PAGE;
    const out: MeetingRowsRead = { filter: f, meetings: [], next: null, total: 0 };
    do {
      const page = await api.listMeetingNotes(f, out.next ?? undefined, Math.min(MAX, wanted - out.meetings.length));
      out.meetings.push(...page.meetings);
      out.next = page.next;
      out.total = page.total;
    } while (out.next && out.meetings.length < wanted);
    return out;
  }

  function show(read: MeetingRowsRead | null): void {
    seq++;
    paging = null;
    filter = read?.filter ?? null;
    rows = read?.meetings ?? [];
    next = read?.next ?? null;
    total = read?.total ?? 0;
  }

  /** A notepad or a meeting changed: the rows are read again. */
  async function refresh(onError: (e: unknown) => void): Promise<void> {
    if (!filter) return;
    const my = ++seq;
    paging = null;
    try {
      const read = await fetch(filter);
      if (my === seq) show(read);
    } catch (e) {
      if (my === seq) onError(e);
    }
  }

  function loadMore(onError: (e: unknown) => void): Promise<void> {
    if (paging) return paging;
    if (!filter || !next) return Promise.resolve();
    const my = seq;
    const reading: Promise<void> = api
      .listMeetingNotes(filter, next, PAGE)
      .then((page) => {
        if (my !== seq) return;
        const known = new Set(rows.map((r) => r.meeting_id));
        rows = [...rows, ...page.meetings.filter((r) => !known.has(r.meeting_id))];
        next = page.next;
        total = page.total;
      })
      .catch((e: unknown) => {
        if (my === seq) onError(e);
      })
      .finally(() => {
        if (paging === reading) paging = null;
      });
    paging = reading;
    return reading;
  }

  return {
    get rows() {
      return rows;
    },
    get next() {
      return next;
    },
    get total() {
      return total;
    },
    fetch,
    show,
    refresh,
    loadMore,
  };
}
