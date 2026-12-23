<script lang="ts">
  // One way to synchronise (Settings › « Synchronisation »): what it is, its switch or its button on
  // the right, and what it holds underneath. `used`: it carries something, its outline says so;
  // `paused`: it would, had the sync not stopped (said instead of its control).
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';

  let { id, title, what, used = false, paused = false, control, children }: {
    /** Of the section; `{id}-title` and `{id}-what` name and describe its control. */
    id: string;
    title: string;
    what: string;
    used?: boolean;
    paused?: boolean;
    control?: Snippet;
    children?: Snippet;
  } = $props();
</script>

<section {id} class="way card" class:used aria-labelledby="{id}-title">
  <div class="head">
    <div class="grow">
      <h2 id="{id}-title">{title}</h2>
      <p class="what" id="{id}-what">{what}</p>
    </div>
    {#if paused}<span class="paused">{t('En pause')}</span>{:else}{@render control?.()}{/if}
  </div>
  {@render children?.()}
</section>

<style>
  .way { padding: 14px 16px; }
  .way + :global(.way) { margin-top: 10px; }
  .used { border-color: var(--accent-line); }
  .head { display: flex; align-items: center; gap: 16px; }
  h2 { font-size: var(--fs-body); font-weight: 600; line-height: 1.4; }
  .paused { font-size: var(--fs-meta); font-weight: 600; white-space: nowrap; color: var(--warn-text); }
  .what { margin-top: 1px; font-size: var(--fs-ui); line-height: 1.5; color: var(--text-2); }
</style>
