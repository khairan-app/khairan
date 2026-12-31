<script lang="ts">
  // What the core says is wrong with the listening, on the screens that show it: what else is transcribed is information,
  // a failure an error. No live region here: `LiveAnnouncer` reads both out.
  import { live } from '../live.svelte';
  import Icon from './Icon.svelte';
</script>

{#if live.s.capture_notice}<p class="told small"><Icon name="info" size={13} />{live.s.capture_notice}</p>{/if}
{#if live.s.last_error}<p class="err small"><Icon name="warn" size={13} />{live.s.last_error}</p>{/if}

<style>
  .err, .told { display: flex; align-items: center; gap: 6px; }
  .err { color: var(--err); }
  .told { color: var(--text-2); }
</style>
