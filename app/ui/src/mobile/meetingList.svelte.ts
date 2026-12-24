// The meetings already held, page after page.
import { api } from '../lib/api';
import type { MeetingFilter, MeetingSummary } from '../lib/types';
import { toastError } from '../lib/ui.svelte';

export const PAGE = 60;

export class MeetingList {
  meetings = $state.raw<MeetingSummary[]>([]);
  loaded = $state(false);
  more = $state(false);
  private filter: MeetingFilter = {};
  private seq = 0;
  private reading = false;

  /** Reads the list again; as many as it shows when the filter is the same, so that its place holds. */
  async load(filter: MeetingFilter = this.filter): Promise<void> {
    const my = ++this.seq;
    const limit = filter === this.filter ? Math.max(PAGE, this.meetings.length) : PAGE;
    this.filter = filter;
    this.reading = false;
    try {
      const l = await api.listMeetings({ ...filter, planned: false, limit });
      if (my !== this.seq) return;
      this.meetings = l;
      this.more = l.length === limit;
    } catch (e) {
      if (my === this.seq) toastError(e);
    } finally {
      if (my === this.seq) this.loaded = true;
    }
  }
  async next(): Promise<void> {
    if (this.reading || !this.more) return;
    this.reading = true;
    const my = this.seq;
    try {
      const l = await api.listMeetings({ ...this.filter, planned: false, limit: PAGE, offset: this.meetings.length });
      if (my !== this.seq) return;
      const shown = new Set(this.meetings.map((m) => m.id));
      this.meetings = [...this.meetings, ...l.filter((m) => !shown.has(m.id))];
      this.more = l.length === PAGE;
    } catch (e) {
      if (my === this.seq) toastError(e);
    } finally {
      if (my === this.seq) this.reading = false;
    }
  }
  stop(): void {
    this.seq++;
  }
}
