import { t } from './i18n.svelte';
import { toast } from './ui.svelte';
import type { MemoDeletion } from './types';

/**
 * Tells what `delete_memo` did (#1169): the note went to the trash, with « Annuler » running
 * `undo`; or it was blank and deleted outright, with nothing to restore and so no « Annuler ».
 */
export function announceMemoDeletion(outcome: MemoDeletion | null | undefined, undo: () => void): void {
  if (outcome?.trashed !== true) {
    toast(t('Note vide supprimée.'));
    return;
  }
  toast(t('Note déplacée dans la corbeille.'), 'info', { action: { label: t('Annuler'), run: undo } });
}
