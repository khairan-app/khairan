<script lang="ts">
  // The note of the day in « La journée » (#1178): its last lines, opening the note. No text for a
  // confidential one (the core sends none).
  import Icon from './Icon.svelte';
  import { href } from '../router.svelte';
  import { t, tn } from '../i18n.svelte';
  import type { DayNote } from '../types';

  let { note }: { note: DayNote } = $props();
</script>

<a class="daynote" href={href(`/notes/${note.id}`)} data-day-note>
  <span class="head">
    <span class="icon"><Icon name="calendar" size={14} /></span>
    <span class="ti">{t('Note du jour')}</span>
    <span class="meta small faint">
      {#if note.confidential}
        <Icon name="lock" size={11} /> {t('Confidentielle')}
      {:else}
        {tn(note.line_count, '{n} ligne', '{n} lignes')} · {t('Ouvrir')}
      {/if}
    </span>
  </span>
  {#each note.lines as line, n (n)}
    <span class="line">
      <span class="h tnum">{line.time}</span>
      <span class="ellipsis">{line.text}</span>
    </span>
  {/each}
</a>

<style>
  .daynote {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 9px 10px;
    margin-bottom: 6px;
    border-radius: 9px;
    background: var(--surface);
    box-shadow: inset 3px 0 0 var(--accent), inset 0 0 0 1px var(--line);
    color: inherit;
    text-decoration: none;
  }
  .daynote:hover { background: var(--hover); }
  .head { display: flex; align-items: center; gap: 8px; }
  .icon { display: inline-flex; color: var(--accent-text); }
  .ti { flex: 1; font-weight: 600; font-size: 13.5px; }
  .meta { display: inline-flex; align-items: center; gap: 4px; }
  /* `--hours` is the column of the day's list, right below (`Today.svelte`). */
  .line { display: grid; grid-template-columns: var(--hours) minmax(0, 1fr); gap: 10px; font-size: 12.5px; color: var(--text-2); }
</style>
