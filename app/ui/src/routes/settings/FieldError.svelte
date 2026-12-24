<script lang="ts" module>
  /** Fields that show their reason beside them; another refused one is told under the header. */
  export const SHOWN_BESIDE = /^(voice\.wake_word|profile\.jira_key_pattern|agent\.(custom_command|max_parallel|live_tool_budget|live_context_seconds|tiers\.\w+\.model)|correlation\.budget|audio\.shortcuts\.\w+)$/;
</script>

<script lang="ts">
  // Why the value of a field is not saved (#1268).
  import { useAutosave } from './autosave.svelte';

  let { path }: { path: string } = $props();
  const autosave = useAutosave();
  const refused = $derived(autosave?.refused[path]);
</script>

{#if refused}<p class="small err" role="alert" data-field-error={path}>{refused.message}</p>{/if}

<style>
  .err { color: var(--err-text); }
</style>
