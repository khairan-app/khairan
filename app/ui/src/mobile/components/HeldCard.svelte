<script lang="ts">
  // Many things deleted elsewhere: nothing goes here before the user says so.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncStatus } from '../../lib/types';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import { push } from '../nav.svelte';
  import { putSync } from '../sync.svelte';
  import { heldWords } from '../syncWords';
  import Ico from './Ico.svelte';

  let { status, list = true }: { status: DeviceSyncStatus; /** With the way to the list. */ list?: boolean } = $props();
  const words = $derived(status.held && heldWords(status.held, status.devices));
  let busy = $state(false);

  async function answer(remove: boolean) {
    if (busy) return;
    if (remove && !(await confirmDialog({ title: t('Supprimer ici aussi ?'), message: t('Ce qui a été effacé pour de bon ne pourra pas être récupéré.'), confirm: t('Supprimer ici aussi'), danger: true }))) return;
    busy = true;
    try {
      putSync(await api.deviceSyncAnswerDeletions(remove));
      toast(remove ? t('Supprimé ici aussi.') : t('Tout est gardé, et reviendra sur vos autres appareils.'), 'ok');
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if words}
  <section class="cd held" aria-label={words.title}>
    <h2><Ico name="trash" size={20} stroke={1.9} /><span>{words.title}</span></h2>
    <p>{words.text}</p>
    {#if list}<button type="button" class="tap see" onclick={() => push({ kind: 'held' })}>{words.see}</button>{/if}
    <div class="two">
      <button type="button" class="bt" disabled={busy} onclick={() => void answer(false)}>{t('Tout garder')}</button>
      <button type="button" class="bt del" disabled={busy} onclick={() => void answer(true)}>{t('Supprimer ici aussi')}</button>
    </div>
  </section>
{/if}

<style>
  .held { margin-top: 14px; padding: 16px; border-color: var(--accent-line); overflow: visible; }
  .held > * { border: 0 !important; }
  h2 { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 9px; font-size: 1.65rem; line-height: 1.35; font-weight: 600; overflow-wrap: anywhere; }
  h2 > :global(.icon) { margin-top: 1px; color: var(--accent-text); }
  p { margin-top: 5px; font-size: 1.55rem; line-height: 1.48; color: var(--text-2); }
  .see { display: block; margin-top: 7px !important; font-size: 1.55rem !important; font-weight: 500 !important; color: var(--accent-text) !important; }
  /* Its area goes up: below are the two buttons. */
  .see::after { top: auto !important; bottom: -6px; transform: translateX(-50%) !important; }
  .two { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr)); gap: 9px; margin-top: 13px; }
  .two .bt { padding: 5px 8px !important; font-size: 1.55rem !important; }
  .del { color: var(--live-text) !important; }
</style>
