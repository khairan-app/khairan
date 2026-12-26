<script lang="ts">
  // A chip that opens a list, and says what was chosen in it.
  import Ico from './Ico.svelte';

  let { label, chosen, onclick }: { label: string; chosen: boolean; onclick: () => void } = $props();
</script>

<button type="button" class="cp f tap" class:chosen aria-haspopup="dialog" {onclick}><span>{label}</span><Ico name="chevdown" size={14} stroke={2} /></button>

<style>
  .chosen { border-color: var(--accent-line) !important; background: var(--accent-soft) !important; color: var(--accent-text) !important; }
</style>
