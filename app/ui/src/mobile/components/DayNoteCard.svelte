<script lang="ts">
  // The note of the day on « Aujourd’hui » (#1178): its last lines, which open it, and the way to add one. With no note yet, only
  // that way: nothing is made by looking. No text for a confidential one (the core sends none).
  import { t } from '../../lib/i18n.svelte';
  import type { DayNote } from '../../lib/types';
  import { isBeside } from '../nav.svelte';
  import { openNotePage } from '../noteActions';
  import { tn } from '../numbers';
  import Ico from './Ico.svelte';

  let { note, onadd }: { note: DayNote | null; onadd: () => void } = $props();
</script>

<div class="cd day-card" data-day-card>
  {#if note}
    <button type="button" class="main" data-day-note aria-current={isBeside('note', note.id)} onclick={() => openNotePage(note.id)}>
      <span class="head">
        <Ico name="calendar" size={18} stroke={1.8} />
        <b>{t('Note du jour')}</b>
        <small>
          {#if note.confidential}<Ico name="lock" size={14} stroke={1.8} />{t('Confidentielle')}{:else}{tn(note.line_count, '{n} ligne', '{n} lignes')}{/if}
        </small>
      </span>
      {#each note.lines as line, n (n)}
        <span class="line">
          <span class="h">{line.time}</span>
          <span class="text">{line.text}</span>
        </span>
      {/each}
    </button>
  {/if}
  <button type="button" class="rw" data-add-line onclick={onadd}>
    <i><Ico name="plus" size={19} stroke={1.8} /></i>
    <span><b>{note ? t('Ajouter une ligne') : t('Ajouter une ligne à la note du jour')}</b></span>
  </button>
</div>

<style>
  .day-card { margin-top: 13px; }
  .main { display: block; width: 100%; min-height: var(--touch); padding: 11px 14px 10px; }
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; }
  .head > :global(.icon) { color: var(--accent-text); }
  .head b { flex: 1; font-weight: 600; font-size: 1.65rem; }
  .head small { display: inline-flex; align-items: center; gap: 4px; font-size: 1.35rem; color: var(--text-2); }
  .line { display: grid; grid-template-columns: var(--hours) minmax(0, 1fr); gap: 9px; margin-top: 4px; font-size: 1.45rem; line-height: 1.4; color: var(--text-2); }
  .h { font-variant-numeric: tabular-nums; }
  .text { display: -webkit-box; overflow: hidden; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .rw { grid-template-columns: 30px minmax(0, 1fr); }
</style>
