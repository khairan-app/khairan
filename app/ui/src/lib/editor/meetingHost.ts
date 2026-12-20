// What a meeting's notepad offers its editor for references (`ReferenceHost`, #1100): the core's
// answers, a note created on the fly, opening a chip, and the notice that a confidential citation
// will be hidden as « (élément confidentiel) » when the meeting's notes leave the computer.
import { api } from '../api';
import { t } from '../i18n.svelte';
import { referenceRoute } from '../references';
import { toast, toastError } from '../ui.svelte';
import { FIND_LIMIT } from './linkMatch';
import type { ReferenceHost } from './references';

export type MeetingHostState = {
  /** The meeting whose notepad is being edited. */
  meetingId: () => string;
  /** The meeting's project, `null` when it has none. */
  projectId: () => number | null;
  /** Whether the meeting is confidential (or the line is an aside): its notes never leave the computer. */
  isConfidentialOrAside: () => boolean;
  navigate: (route: string) => void;
};

export function meetingHost(s: MeetingHostState): ReferenceHost {
  return {
    resolve: async (links) => (await api.resolveLinks(links)) ?? [],
    async find(query, kinds) {
      const projectId = s.projectId();
      const found = await api.findLinkTargets({
        query,
        kinds,
        projectId: projectId ?? undefined,
        limit: FIND_LIMIT + 1,
      });
      const self = s.meetingId();
      // A meeting's notepad does not suggest citing the meeting itself.
      return (found ?? [])
        .filter((x) => !(x.kind === 'meeting' && x.target === self))
        .slice(0, FIND_LIMIT);
    },
    async createNote(title) {
      try {
        return (await api.createMemo({ title, projectId: s.projectId() })).id;
      } catch (e) {
        toastError(e);
        return null;
      }
    },
    open(r) {
      const route = referenceRoute(r);
      if (route) s.navigate(route);
    },
    picked() {
      if (!s.isConfidentialOrAside()) {
        toast(t('Cette référence confidentielle sera masquée dans le compte rendu, les exports et les partages.'));
      }
    },
  };
}
