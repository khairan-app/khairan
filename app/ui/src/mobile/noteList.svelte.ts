// The notes a list shows, page after page, patched by what `steno://memos` says. A list of
// thousands is never read whole.
import { api } from '../lib/api';
import { applyMemoChange } from '../lib/memos';
import { MemoReads } from '../lib/memoReads';
import { shownFolders } from '../lib/memoFolders.svelte';
import { tagKey } from '../lib/tags';
import type { MemoCursor, MemoFilter, MemosChanged, MemoSummary } from '../lib/types';
import { toastError } from '../lib/ui.svelte';

export const PAGE = 50;
const RELOAD_MS = 300;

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

  private keep = (f: MemoFilter) => (m: MemoSummary) => matches(m, f) && !m.pinned_at;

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
