<script lang="ts">
  // Nothing to list yet: what will be there, and how to put something there.
  import type { Snippet } from 'svelte';
  import Ico from './Ico.svelte';
  let { icon, title, text, children }: { icon: string; title: string; text?: string; children?: Snippet } = $props();
</script>

<div class="none">
  <span class="tile"><Ico name={icon} size={29} stroke={1.6} /></span>
  <b>{title}</b>
  {#if text}<p>{text}</p>{/if}
  {@render children?.()}
</div>

<style>
  .none { display: grid; grid-template-columns: minmax(0, 1fr); justify-items: center; padding: 118px 38px 0; text-align: center; overflow-wrap: anywhere; }
  .tile { display: grid; place-items: center; width: 62px; height: 62px; border-radius: 20px; background: var(--accent-soft); color: var(--accent-text); }
  b { margin-top: 16px; font-size: 1.85rem; line-height: 1.35; font-weight: 600; }
  p { margin: 6px 0 20px; font-size: 1.6rem; line-height: 1.45; color: var(--text-2); }
</style>
