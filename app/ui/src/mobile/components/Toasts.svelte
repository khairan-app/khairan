<script lang="ts">
  // Short messages above the tabs, with « Annuler » after a deletion.
  import { fly } from 'svelte/transition';
  import { t } from '../../lib/i18n.svelte';
  import { dismissToast, pauseToast, resumeToast, runToastAction, toasts, type Toast } from '../../lib/ui.svelte';
  import Ico from './Ico.svelte';
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  /** One with a button leaves some time after a touch, and not before: with a screen reader, a button is reached long after its message was
   * read, and the page is told nothing of what is read meanwhile. */
  const untilTouched = (_: HTMLElement, { id, action }: Toast) => {
    if (action) pauseToast(id, 'untouched');
  };
  const touched = () => toasts.list.forEach(({ id }) => resumeToast(id, 'untouched'));
</script>

<svelte:window onpointerdowncapture={touched} onkeydowncapture={touched} onclickcapture={touched} />

<div class="toasts" aria-live="polite">
  {#each toasts.list as item (item.id)}
    <div class="toast" role={item.kind === 'err' ? 'alert' : 'status'} use:untilTouched={item} transition:fly={{ y: 16, duration: reduced ? 0 : 180 }}>
      <span class="tx"><Ico name={item.kind === 'err' ? 'warn' : item.kind === 'info' && !item.action ? 'info' : 'checkcircle'} size={20} />{item.text}</span>
      {#if item.action}<button type="button" class="tap do" onclick={() => runToastAction(item.id)}>{item.action.label}</button>{/if}
      <!-- One that stays until it is closed. -->
      {#if item.kind === 'err'}<button type="button" class="tap" aria-label={t('Fermer le message')} onclick={() => dismissToast(item.id)}><Ico name="x" size={18} stroke={2} /></button>{/if}
    </div>
  {/each}
</div>

<style>
  .toasts { position: absolute; left: 16px; right: 16px; bottom: calc(var(--tabs-h) + var(--safe-b) + var(--above-tabs) + 13px); z-index: 60; display: grid; gap: 8px; pointer-events: none; }
  :global(.side) .toasts { left: calc(var(--rail-l) + 16px); right: calc(var(--rail-r) + 16px); max-width: 560px; margin: 0 auto; }
  :global(.kb) .toasts { bottom: 60px; }
  .toast { display: flex; align-items: center; justify-content: space-between; gap: 14px; min-height: 50px; padding: 8px 17px; border-radius: 15px; background: #1d2b25; color: #eef5f0; font-size: 1.55rem; box-shadow: 0 8px 26px rgba(0, 0, 0, 0.25); pointer-events: auto; }
  .tx { display: flex; flex: 1; align-items: center; gap: 9px; min-width: 0; overflow-wrap: anywhere; }
  /* As wide as a finger: the cross beside it takes the rest. */
  .do { flex: none; min-width: var(--touch); font-weight: 600 !important; text-align: right !important; color: #8dd6b8 !important; }
</style>
