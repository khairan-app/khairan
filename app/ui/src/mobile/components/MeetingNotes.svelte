<script lang="ts">
  // The notes and the marks of a meeting, each at its second. A tap corrects one, slid to the left it is deleted.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Note } from '../../lib/types';
  import { promptDialog, toast, toastError } from '../../lib/ui.svelte';
  import { line } from '../gestures';
  import { second } from '../numbers';
  import Ico from './Ico.svelte';

  let { meeting, notes, fixed = false }: { meeting: string; notes: Note[]; /** The example's: nothing to correct. */ fixed?: boolean } = $props();
  const isMark = (n: Note) => n.kind === 'mark';

  async function edit(n: Note) {
    if (fixed) return;
    const text = await promptDialog({ title: isMark(n) ? t('Nommer ce moment') : t('Corriger la note'), value: n.text, label: t('Texte de la note'), placeholder: isMark(n) ? t('Moment marqué') : undefined });
    if (text === null || text.trim() === n.text.trim()) return;
    // A note emptied is a note deleted; a mark needs no name.
    if (!text.trim() && !isMark(n)) return remove(n);
    await api.updateNote(n.id, text.trim()).catch(toastError);
  }
  async function remove(n: Note) {
    if (fixed) return;
    try {
      await api.deleteNote(n.id);
      toast(isMark(n) ? t('Marque supprimée.') : t('Note supprimée.'), 'info', { duration: 10_000, action: { label: t('Annuler'), run: () => void api.restoreNote(meeting, n).catch(toastError) } });
    } catch (e) {
      toastError(e);
    }
  }
</script>

<ul class="plain">
  {#each notes as n (n.id)}
    <li class="ln" use:line={fixed ? {} : { onLeft: () => void remove(n) }}>
      <span class="under del" aria-hidden="true">{t('Supprimer')}<Ico name="trash" size={20} /></span>
      <button type="button" data-slide data-note-of={n.id} disabled={fixed} onclick={() => void edit(n)}>
        <span class="nt" class:mark={isMark(n)} class:late={n.at_s === null}>
          {#if n.at_s !== null}<time>{second(n.at_s)}</time>{/if}
          <span>{#if isMark(n)}<Ico name="flag" size={16} stroke={1.9} />{/if}<b>{n.text || t('Moment marqué')}</b>{#if n.private}<em>{t('Aparté')}</em>{/if}</span>
        </span>
      </button>
    </li>
  {/each}
</ul>

<style>
  /* A few lines, of any height. */
  .ln { content-visibility: visible; }
  .ln::before { left: 0; right: 0; }
  .ln > button { background: var(--surface) !important; opacity: 1 !important; }
  .nt { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 16px; align-items: baseline; min-height: var(--touch); padding: 11px 15px; font-size: 1.6rem; line-height: 1.4; }
  .nt.late { grid-template-columns: minmax(0, 1fr); }
  time { font-size: 1.45rem; color: var(--accent-text); font-variant-numeric: tabular-nums; }
  .nt > span { overflow-wrap: anywhere; }
  .nt b { font-weight: 400; }
  .mark b { font-weight: 500; }
  .mark > span { color: var(--accent-text); }
  .mark :global(.icon) { margin-right: 8px; vertical-align: -2px; }
  em { margin-left: 8px; font-style: normal; font-size: 1.3rem; color: var(--text-3); }
</style>
