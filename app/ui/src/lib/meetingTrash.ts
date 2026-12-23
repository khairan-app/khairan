// The meetings' 30-day trash (#1258, D-022), as the screens use it.
import { api } from './api';
import { t } from './i18n.svelte';
import { navigate } from './router.svelte';
import type { TrashedMeeting } from './types';
import { toast } from './ui.svelte';

/** The meeting `id` when it is in the trash, else `null`: by its id alone, it answers as unknown. */
export async function findTrashed(id: string): Promise<TrashedMeeting | null> {
  try {
    for (let offset = 0; ; ) {
      const page = await api.listTrashedMeetings({ limit: 200, offset });
      const found = page.meetings.find((m) => m.id === id);
      if (found) return found;
      offset += page.meetings.length;
      if (!page.meetings.length || offset >= page.total) return null;
    }
  } catch {
    return null;
  }
}

/** A link to a meeting that is gone: says so when it is in the trash, and offers to open it. */
export async function sayIfTrashed(id: string): Promise<void> {
  if (!(await findTrashed(id))) return;
  toast(t('Cette réunion est dans la corbeille.'), 'info', {
    duration: 10_000,
    action: { label: t('Ouvrir la corbeille'), run: () => navigate('/meetings/trash') },
  });
}

/**
 * What to say once `m` is out of the trash. `hadProject`: whether it had one when it was deleted;
 * `unknown` when only the trash is left to tell, where a deleted project no longer shows.
 */
export function restoredMessage(m: { project_id?: number | null }, hadProject: boolean | 'unknown'): string {
  if (m.project_id != null || hadProject === false) return t('Réunion restaurée.');
  return hadProject === true ? t('Réunion restaurée, sans projet : le sien a été supprimé.') : t('Réunion restaurée, sans projet.');
}
