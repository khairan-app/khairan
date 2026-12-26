<script lang="ts">
  // « Exporter mes notes » (#1457): a file of the notes and the meetings, for whoever has no computer linked.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { toast, toastError } from '../../lib/ui.svelte';
  import { exporting, startExport } from '../export.svelte';
  import { cancelExport, exportCounts, saveExport, shareExport, type ExportCounts } from '../native';
  import { sync } from '../sync.svelte';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';

  let counts = $state.raw<ExportCounts | null>(null);
  /** Never ticked beforehand. */
  let confidential = $state(false);
  onMount(() => {
    void exportCounts().then((c) => (counts = c), toastError);
    return exporting.forget;
  });
  const alone = $derived(!!sync.status && !sync.status.devices.length);
  const notes = (n: number) => (n === 1 ? t('1 note') : t('{n} notes', { n }));
  const meetings = (n: number) => (n === 1 ? t('1 réunion') : t('{n} réunions', { n }));
  const held = $derived(
    counts && {
      notes: counts.notes + (confidential ? counts.confidential_notes : 0),
      meetings: counts.meetings + (confidential ? counts.confidential_meetings : 0),
    },
  );
  const leftNotes = $derived(confidential ? 0 : (counts?.confidential_notes ?? 0));
  const leftMeetings = $derived(confidential ? 0 : (counts?.confidential_meetings ?? 0));
  const { done, total } = $derived(exporting.progress);
  const ask = (what: () => Promise<unknown>) => void what().catch(toastError);
  /** Saving or sending: one system window at a time, or the first save deletes what the second is to copy. */
  let handing = false;
  let busy = $state(false);
  function hand(what: () => Promise<unknown>) {
    // `handing`, as a second tap can come before the page shows the button as disabled.
    if (handing) return;
    handing = busy = true;
    ask(() => what().finally(() => (handing = busy = false)));
  }
  async function save() {
    if (!(await saveExport())) return;
    exporting.forget();
    toast(t('Fichier enregistré.'), 'ok');
  }
</script>

<h1 class="t1 inner">{t('Exporter mes notes')}</h1>
{#if alone}<p class="pp alone">{t('Vos notes ne sont que sur ce téléphone.')}</p>{/if}
<p class="pp">{t('Khairan met vos notes, avec leurs images et leurs fichiers, et vos réunions terminées dans un fichier .zip. Gardez-le où vous voulez. « Importer des notes » le relit, sur un ordinateur comme sur un téléphone.')}</p>
{#if held && counts}
  <div class="cd text">
    {#if held.notes || held.meetings}
      <p><b>{notes(held.notes)}, {meetings(held.meetings)}</b></p>
    {:else}
      <p>{t('Il n’y a rien à exporter.')}</p>
    {/if}
    {#if leftNotes}<p>{leftNotes === 1 ? t('1 note confidentielle laissée de côté') : t('{n} notes confidentielles laissées de côté', { n: leftNotes })}</p>{/if}
    {#if leftMeetings}<p>{leftMeetings === 1 ? t('1 réunion confidentielle laissée de côté') : t('{n} réunions confidentielles laissées de côté', { n: leftMeetings })}</p>{/if}
  </div>
  {#if counts.confidential_notes || counts.confidential_meetings}
    <div class="cd">
      <Row icon="lock" label={t('Inclure ce qui est confidentiel')} sub={t('Qui reçoit le fichier peut tout y lire')} checked={confidential} disabled={exporting.writing} onclick={() => (confidential = !confidential)} />
    </div>
  {/if}
{/if}
{#if exporting.writing}
  <div class="cd model" aria-live="polite">
    <div class="line"><b>{t('Préparation du fichier')}</b>{#if total}<span>{t('{done} sur {total}', { done, total })}</span>{/if}</div>
    <span class="bar" role="progressbar" aria-label={t('Préparation du fichier')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={total ? Math.round((done / total) * 100) : 0}><i style:width="{total ? (done / total) * 100 : 0}%"></i></span>
    <button type="button" class="bt" onclick={() => ask(cancelExport)}>{t('Annuler')}</button>
  </div>
{:else if exporting.ready}
  {@const files = exporting.ready.files}
  <p class="pp said" role="status">{files === 1 ? t('Le fichier est prêt.') : t('{n} fichiers sont prêts : il y avait trop à mettre dans un seul. Sur l’ordinateur, importez-les un par un.', { n: files })}</p>
  <button type="button" class="bt pri big wide" disabled={busy} onclick={() => hand(save)}><Ico name="download" size={18} stroke={1.8} />{t('Enregistrer dans Fichiers')}</button>
  <button type="button" class="bt big wide" disabled={busy} onclick={() => hand(shareExport)}><Ico name="share" size={18} stroke={1.8} />{t('Envoyer…')}</button>
{:else}
  <button type="button" class="bt pri big wide" disabled={!held || !(held.notes || held.meetings)} onclick={() => void startExport(confidential)}><Ico name="share" size={18} stroke={1.8} />{t('Exporter')}</button>
{/if}

<style>
  .alone { margin-bottom: 9px; font-weight: 600; color: var(--text); }
  .text { margin-top: 18px; padding: 14px 16px; }
  .text p { margin: 0; border: 0; font-size: 1.55rem; line-height: 1.45; color: var(--text-2); }
  .text p + p { margin-top: 8px; }
  .text b { color: var(--text); }
  .said { margin-top: 18px; }
  .model { margin-top: 18px; padding: 16px; }
  .line { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 14px; font-size: 1.65rem; line-height: 1.4; }
  .line span { color: var(--text-2); font-variant-numeric: tabular-nums; }
  .bar { display: block; height: 6px; margin-top: 11px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms; }
  .model .bt { margin-top: 13px; }
</style>
