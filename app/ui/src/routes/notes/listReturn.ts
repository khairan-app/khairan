// The « Notes » list left for a meeting opened from one of its rows (#1297): the next visit finds it
// as it was, once. Held in memory only, never written to disk.
import type { MemoSort } from '../../lib/types';

/** The sidebar's choice (`notesPlace`): a project filter and a folder. */
export type ListPlace = { project: string; folder: number | null };

export type LeftList = {
  /** The address it was left at: `/notes`, or the note open beside the list. */
  path: string;
  query: string;
  place: ListPlace;
  tag: string;
  origin: 'all' | 'outside' | 'meeting';
  sort: MemoSort;
  /** Rows that were read: notes, meetings, notes of the day of the open group. */
  notes: number;
  meetings: number;
  days: number;
  /** The row the meeting was opened from, and where it was from the top of the list. */
  meetingId: string;
  offset: number;
  scroll: number;
  /** How far the pane that holds the list was scrolled: it scrolls in a small window. */
  pane: number;
};

let kept: LeftList | null = null;

export function leaveList(list: LeftList): void {
  kept = list;
}

/**
 * What a visit of « Notes » shows: the place, and what was left when this visit is the way back.
 * A project or a folder chosen since, or an address that asks for something else, wins over it.
 */
export function openList(visit: { path: string; query: Record<string, string>; place: ListPlace }): { place: ListPlace; left: LeftList | null } {
  const left = kept;
  kept = null;
  const fresh = { place: { project: 'all', folder: null }, left: null };
  if (!left) return fresh;
  if (visit.place.project !== left.place.project || visit.place.folder !== left.place.folder) return { place: { ...visit.place }, left: null };
  if (Object.keys(visit.query).length || (visit.path !== '/notes' && visit.path !== left.path)) return fresh;
  return { place: left.place, left };
}
