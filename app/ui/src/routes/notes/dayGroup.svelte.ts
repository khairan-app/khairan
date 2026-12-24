// The notes of the day in the « Notes » list (#1178): gathered behind one line, latest day first,
// read by pages of days. The core leaves them out of the list (`groupDayNotes`); this holds the
// line's count and last day, the rows shown while it is open, and keeps them with each change.
import { api } from '../../lib/api';
import type { MemoReads } from '../../lib/memoReads';
import type { DayNotePage, MemoFilter, MemoPage, MemoSummary, MemosChanged } from '../../lib/types';

/** Rows shown when the group opens, then per « Voir les précédentes ». */
const FIRST = 5;
const PAGE = 31;
/** The core's largest page: a reload keeps at most that many rows. */
const MAX = 200;
const KEY = 'khairan.notes.days';

function savedOpen(): boolean {
  try {
    return localStorage.getItem(KEY) === 'open';
  } catch {
    return false; // Storage unavailable.
  }
}

/** What a read of the group gave, applied by `show` together with the list's page. */
export type DayGroupRead = { filter: MemoFilter; page: DayNotePage };

export function createDayGroup(reads: MemoReads, keep: (m: MemoSummary, f: MemoFilter) => boolean) {
  let open = $state(savedOpen());
  let total = $state(0);
  /** The latest day among them, `null` when there is none. */
  let latest = $state<string | null>(null);
  let rows = $state.raw<MemoSummary[]>([]);
  let next = $state.raw<string | null>(null);
  /** The filter of what is shown; `null` for a list that is not grouped (a search). */
  let filter: MemoFilter | null = null;
  /** A newer read or filter replaces an older one in flight. */
  let seq = 0;
  let paging = false;

  const query = (f: MemoFilter, before?: string, limit?: number) =>
    reads.read(api.listDayNotes(f, before, limit) as Promise<unknown> as Promise<MemoPage>, {
      keep: (m) => keep(m, f) && !m.pinned_at,
      order: 'fixed',
    }) as Promise<unknown> as Promise<DayNotePage>;

  /** Reads the group of the list `f`: its count and latest day, and its rows when it is open. */
  async function fetch(f: MemoFilter): Promise<DayGroupRead | null> {
    if (!f.groupDayNotes) return null;
    const same = filter !== null && JSON.stringify(filter) === JSON.stringify(f);
    const shown = open && same ? Math.min(Math.max(rows.length, FIRST), MAX) : open ? FIRST : 1;
    return { filter: f, page: await query(f, undefined, shown) };
  }

  function show(read: DayGroupRead | null) {
    seq++;
    filter = read?.filter ?? null;
    total = read?.page.total ?? 0;
    latest = read?.page.memos[0]?.day ?? null;
    rows = read && open ? read.page.memos : [];
    next = read && open ? read.page.next : null;
  }

  async function refresh(onError: (e: unknown) => void) {
    if (!filter) return;
    const my = ++seq;
    try {
      const read = await fetch(filter);
      if (my === seq) show(read);
    } catch (e) {
      if (my === seq) onError(e);
    }
  }

  async function setOpen(on: boolean, onError: (e: unknown) => void) {
    open = on;
    try {
      localStorage.setItem(KEY, on ? 'open' : 'closed');
    } catch {
      // Storage unavailable: it lasts as long as the screen.
    }
    if (on) await refresh(onError);
    else {
      seq++;
      rows = [];
      next = null;
    }
  }

  /** The next page of days, after the rows shown. */
  async function loadMore(onError: (e: unknown) => void) {
    if (paging || !filter || !next) return;
    paging = true;
    const my = seq;
    try {
      const page = await query(filter, next, PAGE);
      if (my !== seq) return;
      rows = [...rows, ...page.memos];
      next = page.next;
      total = page.total;
    } catch (e) {
      if (my === seq) onError(e);
    } finally {
      paging = false;
    }
  }

  /**
   * One note changed (never a pinned one: the list reads again for those). Its row is patched at
   * once. `true` when the count or the rows may have changed: the group is to be read again.
   */
  function changed(ev: MemosChanged): boolean {
    if (!filter || ev.id === null) return false;
    const at = rows.findIndex((m) => m.id === ev.id);
    const memo = ev.change === 'deleted' ? null : ev.memo;
    const kept = !!memo?.day && keep(memo, filter);
    if (at >= 0) {
      rows = kept ? rows.map((m, i) => (i === at ? memo! : m)) : rows.filter((_, i) => i !== at);
      return !kept;
    }
    if (!memo) return total > 0;
    if (!memo.day) return false;
    // A save of a note's text moves it neither in nor out; only a new day changes the line.
    return ev.change !== 'body' || (kept && (latest === null || memo.day > latest));
  }

  return {
    get open() {
      return open;
    },
    get total() {
      return total;
    },
    get latest() {
      return latest;
    },
    get rows() {
      return rows;
    },
    get next() {
      return next;
    },
    fetch,
    show,
    refresh,
    setOpen,
    loadMore,
    changed,
  };
}
