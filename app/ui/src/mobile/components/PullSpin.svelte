<script lang="ts">
  // What a list pulled down shows: a disc that comes with the finger, then turns while the computers are asked.
  import { t } from '../../lib/i18n.svelte';
  import { PULL_PX } from '../pull';
  import Ico from './Ico.svelte';
  let { px, ready, busy }: { px: number; ready: boolean; busy: boolean } = $props();
  const y = $derived(busy ? PULL_PX * 0.62 : px * 0.62);
</script>

{#if px || busy}
  <div class="spin" class:ready class:busy style:transform="translateY({y}px)" style:opacity={busy ? 1 : Math.min(1, px / PULL_PX)} role={busy ? 'status' : undefined}>
    <i style:transform={busy ? undefined : `rotate(${px * 3}deg)`}><Ico name="refresh" size={20} stroke={2} /></i>
    {#if busy}<span class="sr-only">{t('Synchronisation en cours…')}</span>{/if}
  </div>
{/if}

<style>
  .spin { position: absolute; top: var(--safe-t); left: calc(50% - 19px); z-index: 6; display: grid; place-items: center; width: 38px; height: 38px; border-radius: 50%; background: var(--surface); border: 1px solid var(--line); color: var(--text-2); box-shadow: var(--shadow-md, 0 3px 12px rgba(0, 0, 0, 0.16)); pointer-events: none; }
  .ready, .busy { color: var(--accent-text); border-color: var(--accent-line); }
  i { display: grid; }
  .busy i { animation: turn 900ms linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
</style>
