<script lang="ts">
  // A meeting page with nothing to show: the meeting is in the trash (#1258), or unknown.
  import { api } from '../../lib/api';
  import { href } from '../../lib/router.svelte';
  import { findTrashed, restoredMessage } from '../../lib/meetingTrash';
  import { shortDate } from '../../lib/format';
  import { toast, toastError } from '../../lib/ui.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { TrashedMeeting } from '../../lib/types';
  import Icon from '../../lib/components/Icon.svelte';

  let { id, error, onrestored }: { id: string; error: string; onrestored: () => void } = $props();

  /** `undefined` while the trash is being read: « introuvable » must not flash first. */
  let trashed = $state<TrashedMeeting | null | undefined>(undefined);
  $effect(() => {
    void findTrashed(id).then((m) => (trashed = m));
  });

  async function restore() {
    if (!trashed) return;
    try {
      const back = await api.restoreMeeting(id);
      toast(restoredMessage(back, trashed.project_id != null ? true : 'unknown'), 'ok');
      onrestored();
    } catch (e) {
      toastError(e);
    }
  }
</script>

{#if trashed}
  <div class="empty full">
    <Icon name="trash" size={28} />
    <h2>{t('Cette réunion est dans la corbeille')}</h2>
    <p>{trashed.title ?? t('Réunion sans titre')}{' · '}{t('Supprimée le {date}', { date: shortDate(trashed.deleted_at) })}</p>
    <div class="row">
      <button type="button" class="btn primary" onclick={() => void restore()}>{t('Restaurer')}</button>
      <a class="btn" href={href('/meetings/trash')}>{t('Ouvrir la corbeille')}</a>
    </div>
  </div>
{:else if trashed === null}
  <div class="empty full">
    <Icon name="warn" size={28} />
    <h2>{error}</h2>
    <a class="btn" href={href('/meetings')}>{t('Retour à la liste')}</a>
  </div>
{/if}

<style>
  .empty.full { height: 100%; }
  .row { gap: 8px; }
</style>
