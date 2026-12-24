// The sheets any screen can open (a note's menu, an action…). `Frame.svelte` draws them, one of each at most.
import type { Action, Meeting, MemoSummary } from '../lib/types';

/** What a note's menu needs of it: a line of a list has it, and the open note too. */
export type NoteOfMenu = Pick<MemoSummary, 'id' | 'title' | 'first_line' | 'created_at' | 'project_id' | 'folder_id' | 'confidential' | 'tags' | 'pinned_at'>;
export type MeetingOfMenu = Meeting & { tags?: string[] };

export const sheets = $state<{
  note: NoteOfMenu | null;
  meeting: MeetingOfMenu | null;
  action: Action | null;
  tags: { of: 'note' | 'meeting'; id: string; tags: string[] } | null;
  folders: boolean;
  /** « Later »: what the next versions of the app will do from here. */
  later: 'record' | 'link' | null;
}>({ note: null, meeting: null, action: null, tags: null, folders: false, later: null });

/** A note open on a page: its text may be ahead of the core's. */
export type OpenNote = {
  /** What was typed is saved; `false` when it could not be. */
  save: () => Promise<boolean>;
  restore: (body: string) => Promise<void>;
};
const open = new Map<number, OpenNote>();
export function registerOpenNote(id: number, note: OpenNote): () => void {
  open.set(id, note);
  return () => {
    if (open.get(id) === note) open.delete(id);
  };
}
export const openNote = (id: number): OpenNote | undefined => open.get(id);
