<script lang="ts">
  // What a sheet says when it cannot do what it is for: a drawing, a title, why, and what to do instead.
  import type { Snippet } from 'svelte';
  import Ico from './Ico.svelte';
  let { icon, title, text, bad = false, children }: { icon: string; title: string; text: string; bad?: boolean; children?: Snippet } = $props();
</script>

<div class="notice">
  <span class:bad><Ico name={icon} size={29} stroke={1.6} /></span>
  <h3>{title}</h3>
  <p>{text}</p>
</div>
{@render children?.()}

<style>
  .notice { display: grid; justify-items: center; padding: 8px 32px 6px; text-align: center; }
  span { display: grid; place-items: center; width: 66px; height: 66px; border-radius: 20px; background: var(--accent-soft-2); color: var(--accent-text); }
  span.bad { background: var(--live-soft); color: var(--live-text); }
  h3 { margin-top: 20px; font-size: 2.15rem; line-height: 1.3; font-weight: 600; letter-spacing: -0.015em; text-wrap: balance; }
  p { margin-top: 6px; font-size: 1.6rem; line-height: 1.45; color: var(--text-2); }
</style>
