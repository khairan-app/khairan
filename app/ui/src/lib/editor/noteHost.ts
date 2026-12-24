// What a note page offers its editor for references (`ReferenceHost`): the core's answers, a
// note created on the fly, opening a chip, and the warning that a confidential pick makes the
// note confidential.
import { api } from '../api';
import { t } from '../i18n.svelte';
import { referenceRoute } from '../references';
import { toast, toastError } from '../ui.svelte';
import { FIND_LIMIT } from './linkMatch';
import type { ReferenceHost } from './references';

export type NoteHostState = {
  /** The project of the note being edited. */
  projectId: () => number | null;
  /** The note being edited, `null` while it is not created yet. */
  selfId: () => number | null;
  /** Whether the note is confidential now. */
  confidential: () => boolean;
  navigate: (route: string) => void;
  /**
   * Saves `body` as the note's text after the editor is gone, once the writes already queued are
   * done; `false` when it could not (the note was deleted, or the write failed and was reported).
   */
  amend: (body: string) => Promise<boolean>;
};

export function noteHost(s: NoteHostState): ReferenceHost {
  return {
    resolve: async (links) => (await api.resolveLinks(links)) ?? [],
    async resolveWikilinks(names) {
      const id = s.selfId();
      return id === null ? null : ((await api.resolveWikilinks(id, names)) ?? []);
    },
    async find(query, kinds) {
      const projectId = s.projectId();
      // One more than shown: with the note itself left out, fewer than `FIND_LIMIT` still means
      // the core had no other match, which lets the menu narrow its list as the user types.
      const self = s.selfId();
      const found = await api.findLinkTargets({ query, kinds, projectId: projectId ?? undefined, limit: FIND_LIMIT + 1, memoId: self ?? undefined });
      // A note cannot cite itself from the menu.
      return (found ?? []).filter((x) => !(self !== null && x.kind === 'note' && x.target === String(self))).slice(0, FIND_LIMIT);
    },
    async createNote(title) {
      try {
        // Same project as this note; not confidential by itself (the core makes it so if needed).
        return (await api.createMemo({ title, projectId: s.projectId() })).id;
      } catch (e) {
        toastError(e);
        return null;
      }
    },
    async createdAfterClose(body, created) {
      if (await s.amend(body)) return;
      // Nowhere to put its reference: the new note, still empty, goes too. Not something the user
      // asked for in so many words, so a failure (already deleted) is not reported.
      await api.deleteMemo(created).catch(() => {});
    },
    open(r) {
      const route = referenceRoute(r);
      if (route) s.navigate(route);
    },
    picked() {
      if (!s.confidential()) toast(t('Cette note deviendra confidentielle : elle cite un contenu confidentiel.'));
    },
    selfId: s.selfId,
    setActionStatus: (id, done) => api.setActionStatus(id, done ? 'done' : 'open'),
    confidential: s.confidential,
    meetingActions: async (id) => (await api.getMeeting(id)).actions,
    openActions: async () => (await api.listActions({ status: 'open' })) ?? [],
  };
}
