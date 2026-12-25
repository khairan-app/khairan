<script lang="ts">
  // The rare settings of a section, folded at its end (#1320). It opens by itself, and stays open,
  // while it holds a problem: a folded part never hides a refused value or a warning.
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { useAutosave } from './autosave.svelte';

  let {
    paths = [],
    problem = false,
    children,
  }: {
    /** The settings inside, by their path: one that is not saved opens the part. */
    paths?: string[];
    /** A warning or an error shown inside. */
    problem?: boolean;
    children: Snippet;
  } = $props();

  const autosave = useAutosave();
  const held = $derived(problem || paths.some((p) => autosave?.notSaved(p)));
  let part: HTMLDetailsElement | undefined = $state();

  $effect(() => {
    if (held && part) part.open = true;
  });
</script>

<details
  class="advanced"
  data-advanced
  bind:this={part}
  ontoggle={() => {
    if (held && part) part.open = true;
  }}
>
  <summary>{t('Avancé')}</summary>
  <div class="body">{@render children()}</div>
</details>

<style>
  .advanced { margin-top: 24px; }
  summary { display: flex; align-items: center; gap: 6px; width: max-content; min-height: 28px; padding: 0 4px; border-radius: var(--radius); cursor: pointer; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); list-style: none; }
  summary::-webkit-details-marker { display: none; }
  summary::before { content: '›'; font-size: var(--fs-body); line-height: 1; transition: transform var(--t-fast) var(--ease); }
  .advanced[open] > summary::before { transform: rotate(90deg); }
  summary:hover { color: var(--text); }
  summary:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
  .body { display: flex; flex-direction: column; }
</style>
