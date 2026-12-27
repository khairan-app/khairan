// The notes a list shows, page after page, patched by what `steno://memos` says. A list of
// thousands is never read whole.
import { api } from '../lib/api';
import { applyMemoChange } from '../lib/memos';
import { MemoReads } from '../lib/memoReads';
import { notesPlace, shownFolders } from '../lib/memoFolders.svelte';
import { tagKey } from '../lib/tags';
import type { DayNotePage, MemoCursor, MemoFilter, MemoPage, MemosChanged, MemoSummary } from '../lib/types';
import { toastError } from '../lib/ui.svelte';
import { place } from './place.svelte';

export const PAGE = 50;
const RELOAD_MS = 300;

/** What « Notes » is filtered by: a project, a folder, a tag. */
export function placeFilter(): MemoFilter {
  const f: MemoFilter = {};
  if (notesPlace.folder !== null) f.folderId = notesPlace.folder;
  else if (notesPlace.project === 'none') f.noProject = true;
  else if (notesPlace.project !== 'all') f.projectId = Number(notesPlace.project);
  if (place.tag) f.tag = place.tag;
  return f;
}

export function matches(m: MemoSummary, f: MemoFilter): boolean {
  if (f.noProject && m.project_id !== null) return false;
  if (f.projectId !== undefined && m.project_id !== f.projectId) return false;
  if (f.folderId !== undefined && (m.folder_id == null || !shownFolders(f.folderId)?.has(m.folder_id))) return false;
  return !f.tag || m.tags.some((x) => tagKey(x) === tagKey(f.tag ?? ''));
}

export class NoteList {
  notes = $state.raw<MemoSummary[]>([]);
  pinned = $state.raw<MemoSummary[]>([]);
  loaded = $state(false);
  /** Older notes are left to read. */
  more = $state(false);
  private filter: MemoFilter = {};
  private seq = 0;
  private reads = new MemoReads();
  private reading: Promise<void> | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** With `groupDayNotes`, the notes of the day are not in the list: `DayList` has them. */
  private keep = (f: MemoFilter) => (m: MemoSummary) => matches(m, f) && !m.pinned_at && !(f.groupDayNotes && m.day);

  /** Reads the list under `filter`; as many notes as it already shows, so that its place holds. */
  async load(filter: MemoFilter = this.filter): Promise<void> {
    const my = ++this.seq;
    const same = filter === this.filter;
    this.filter = filter;
    this.reading = null;
    const limit = same ? Math.min(500, Math.max(PAGE, this.notes.length)) : PAGE;
    try {
      const page = await this.reads.read(api.listMemoSummaries({ ...filter, pinsFirst: true, limit }), { keep: this.keep(filter), order: 'recent' });
      if (my !== this.seq) return;
      this.notes = page.memos;
      this.pinned = page.pinned ?? [];
      this.more = page.next !== null;
    } catch (e) {
      if (my === this.seq) toastError(e);
    } finally {
      if (my === this.seq) this.loaded = true;
    }
  }

  /** The next page, after the last line shown. */
  next(): Promise<void> {
    if (this.reading) return this.reading;
    const last: MemoCursor | undefined = this.notes.at(-1);
    if (!this.more || !last) return Promise.resolve();
    const my = this.seq;
    const f = this.filter;
    const reading = (async () => {
      try {
        const page = await this.reads.read(api.listMemoSummaries({ ...f, pinsFirst: true, limit: PAGE, after: { updated_at: last.updated_at, id: last.id } }), { keep: this.keep(f), order: 'fixed' });
        if (my !== this.seq) return;
        const shown = new Set([...this.pinned, ...this.notes].map((m) => m.id));
        this.notes = [...this.notes, ...page.memos.filter((m) => !shown.has(m.id))];
        this.more = page.next !== null;
      } catch (e) {
        if (my === this.seq) toastError(e);
      }
    })().finally(() => {
      if (this.reading === reading) this.reading = null;
    });
    this.reading = reading;
    return reading;
  }

  changed(ev: MemosChanged): void {
    this.reads.saw(ev);
    const pin = !!ev.memo?.pinned_at || (ev.id !== null && this.pinned.some((m) => m.id === ev.id));
    const patched = pin ? null : applyMemoChange(this.notes, ev, { keep: this.keep(this.filter), order: 'recent', complete: !this.more });
    if (patched && (patched.length || !this.more)) this.notes = patched;
    else this.soon();
  }
  /** Events come in bursts: one read for them all. */
  private soon() {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.load(), RELOAD_MS);
  }
  stop(): void {
    clearTimeout(this.timer);
    this.seq++;
  }
}

/** The days shown when their page opens, then at each end of it. */
export const DAYS = 31;

/**
 * The notes of the day, latest day first, pages of them at a time (`list_day_notes`); a pinned one is with the pinned notes.
 * Read again as a whole after a change: they are few, one a day.
 */
export class DayList {
  notes = $state.raw<MemoSummary[]>([]);
  total = $state(0);
  loaded = $state(false);
  private filter: MemoFilter = {};
  private after: string | null = null;
  private seq = 0;
  private paging = false;
  private reads = new MemoReads();
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** `size`: 1 for the line of « Notes », which only says how many and the last. */
  constructor(private readonly size = DAYS) {}

  private read(f: MemoFilter, before: string | undefined, limit: number): Promise<DayNotePage> {
    const asked = api.listDayNotes({ ...f, pinsFirst: true }, before, limit) as Promise<unknown> as Promise<MemoPage>;
    return this.reads.read(asked, { keep: (m) => matches(m, f) && !m.pinned_at, order: 'fixed' }) as Promise<unknown> as Promise<DayNotePage>;
  }

  /** Reads under `filter`; as many days as it already shows, so that its place holds (200 at most, as the core gives). */
  async load(filter: MemoFilter = this.filter): Promise<void> {
    const my = ++this.seq;
    const same = JSON.stringify(filter) === JSON.stringify(this.filter);
    this.filter = filter;
    try {
      const page = await this.read(filter, undefined, Math.min(200, Math.max(this.size, same ? this.notes.length : 0)));
      if (my !== this.seq) return;
      this.notes = page.memos;
      this.total = page.total;
      this.after = page.next;
    } catch (e) {
      if (my === this.seq) toastError(e);
    } finally {
      if (my === this.seq) this.loaded = true;
    }
  }

  get more(): boolean {
    return this.after !== null;
  }

  async next(): Promise<void> {
    if (this.paging || this.after === null) return;
    this.paging = true;
    const my = this.seq;
    try {
      const page = await this.read(this.filter, this.after, DAYS);
      if (my !== this.seq) return;
      this.notes = [...this.notes, ...page.memos];
      this.total = page.total;
      this.after = page.next;
    } catch (e) {
      if (my === this.seq) toastError(e);
    } finally {
      this.paging = false;
    }
  }

  changed(ev: MemosChanged): void {
    this.reads.saw(ev);
    // A line shown changes where it is; anything that may bring or take away a day is read.
    const at = this.notes.findIndex((m) => m.id === ev.id);
    const memo = ev.change === 'deleted' ? null : ev.memo;
    if (ev.id !== null && memo && !memo.day && at < 0) return;
    if (at >= 0 && memo?.day && !memo.pinned_at && matches(memo, this.filter)) {
      this.notes = this.notes.map((m, i) => (i === at ? memo : m));
      return;
    }
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.load(), RELOAD_MS);
  }

  stop(): void {
    clearTimeout(this.timer);
    this.seq++;
  }
}
