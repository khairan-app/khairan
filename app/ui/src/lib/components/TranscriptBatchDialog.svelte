<script lang="ts">
  // Batch window (issue #1050): many transcripts at once, from a folder of transcript files or
  // from the CSV file Granola exports. First how to get one (Granola's own files are encrypted:
  // Khairan reads only what the user exported), then what the core read in it, one line per
  // file or row, each with a checkbox; the project and confidentiality apply to all. Nothing is
  // written before « Importer ». Items already imported, or that cannot be, are not selectable.
  import { api, isTauri } from '../api';
  import { navigate } from '../router.svelte';
  import { batch, closeTranscriptBatch, openBatchPath, pickTranscriptBatch } from '../transcriptImport.svelte';
  import { loadProjects, pickable, projects } from '../projects.svelte';
  import { shortDate, time } from '../format';
  import { toast } from '../ui.svelte';
  import { t, tn } from '../i18n.svelte';
  import type { TranscriptBatchItem, TranscriptBatchOutcome } from '../types';

  let el: HTMLDialogElement | undefined = $state();
  let path = $state('');
  let chosen = $state<Set<string>>(new Set());
  let project = $state('');
  let confidential = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let outcome = $state<TranscriptBatchOutcome | null>(null);

  const preview = $derived(batch.preview);
  const importable = $derived((preview?.items ?? []).filter((i) => !i.error && !i.existing));
  const allChosen = $derived(importable.length > 0 && importable.every((i) => chosen.has(i.key)));

  $effect(() => {
    if (batch.open && el && !el.open) {
      error = null;
      outcome = null;
      el.showModal();
    } else if (!batch.open && el?.open) el.close();
  });

  // A new folder or export: every item that can be imported is chosen.
  $effect(() => {
    const p = batch.preview;
    if (!p) return;
    chosen = new Set(p.items.filter((i) => !i.error && !i.existing).map((i) => i.key));
    project = '';
    confidential = false;
    error = null;
    outcome = null;
    void loadProjects();
  });

  function toggle(key: string, on: boolean) {
    const next = new Set(chosen);
    if (on) next.add(key);
    else next.delete(key);
    chosen = next;
  }

  function toggleAll(on: boolean) {
    chosen = new Set(on ? importable.map((i) => i.key) : []);
  }

  /** « 12 phrases · notes · 2 participants », or why it cannot be imported. */
  function details(i: TranscriptBatchItem): string {
    const parts: string[] = [];
    if (i.started_at) parts.push(`${shortDate(i.started_at)} ${time(i.started_at)}`);
    if (i.sentences) parts.push(tn(i.sentences, '{n} phrase', '{n} phrases'));
    if (i.notes) parts.push(t('notes'));
    if (i.participants) parts.push(tn(i.participants, '{n} participant', '{n} participants'));
    return parts.join(' · ');
  }

  async function choosePath() {
    if (!path.trim()) return;
    await openBatchPath(path.trim());
  }

  async function submit() {
    if (!preview || busy || chosen.size === 0) return;
    busy = true;
    error = null;
    try {
      const keys = importable.filter((i) => chosen.has(i.key)).map((i) => i.key);
      const r = await api.importTranscriptBatch(preview.path, keys, { projectId: project ? Number(project) : null, confidential });
      if (r.failed.length) outcome = r;
      else {
        closeTranscriptBatch();
        navigate('/meetings');
      }
      if (r.created.length) toast(tn(r.created.length, '{n} réunion importée.', '{n} réunions importées.'));
    } catch (e) {
      // The core's message, already in the interface language.
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); closeTranscriptBatch(); }} aria-labelledby="transcript-batch-title">
  {#if batch.open}
    <div class="body">
      <h2 id="transcript-batch-title">{t('Importer des transcriptions')}</h2>
      {#if outcome}
        <p role="status">
          {tn(outcome.created.length, '{n} réunion importée', '{n} réunions importées')}{#if outcome.existing}{' · '}{tn(outcome.existing, '{n} déjà présente', '{n} déjà présentes')}{/if}
        </p>
        <p class="small muted">{tn(outcome.failed.length, '{n} élément n’a pas pu être importé :', '{n} éléments n’ont pas pu être importés :')}</p>
        <ul class="items">
          {#each outcome.failed as f (f.key)}
            <li class="item"><span class="name">{f.title}</span><span class="err small">{f.error}</span></li>
          {/each}
        </ul>
        <div class="row actions">
          <button type="button" class="btn primary" onclick={() => { closeTranscriptBatch(); navigate('/meetings'); }}>{t('Fermer')}</button>
        </div>
      {:else if !preview}
        <p class="small">{t('Un dossier de transcriptions (VTT, SRT, texte, Markdown), comme ceux qu’écrivent les outils d’export de Granola, ou le fichier CSV que Granola exporte. Chaque fichier ou ligne devient une réunion.')}</p>
        <p class="small muted">{t('Depuis Granola : Réglages → Profil → « Generate CSV », puis enregistrez le fichier reçu par e-mail.')}</p>
        <p class="faint small">{t('Expérimental : Granola ne documente pas son export. Khairan ne lit pas les fichiers de Granola (chiffrés) et ne se connecte pas à son service : seulement ce que vous avez exporté, sur cet ordinateur.')}</p>
        {#if isTauri}
          <div class="row actions">
            <button type="button" class="btn" onclick={closeTranscriptBatch}>{t('Annuler')}</button>
            <button type="button" class="btn" disabled={batch.reading} onclick={() => pickTranscriptBatch(true)}>{t('Choisir un dossier…')}</button>
            <button type="button" class="btn primary" disabled={batch.reading} onclick={() => pickTranscriptBatch(false)}>{t('Choisir un export Granola…')}</button>
          </div>
        {:else}
          <form class="col" onsubmit={(e) => { e.preventDefault(); void choosePath(); }}>
            <label class="col">
              <span class="small muted">{t('Chemin du dossier ou de l’export (.csv)')}</span>
              <input class="input" bind:value={path} placeholder="/home/…/granola-export.csv" aria-label={t('Chemin du dossier ou de l’export (.csv)')} />
            </label>
            <div class="row actions">
              <button type="button" class="btn" onclick={closeTranscriptBatch}>{t('Annuler')}</button>
              <button type="submit" class="btn primary" disabled={!path.trim() || batch.reading}>{t('Continuer')}</button>
            </div>
          </form>
        {/if}
      {:else}
        <form class="col" onsubmit={(e) => { e.preventDefault(); void submit(); }}>
          <div class="card">
            <p class="mtitle name">{preview.name}</p>
            <p class="small muted">
              {preview.source === 'granola_csv' ? t('Export Granola') : t('Dossier')}{' · '}{tn(preview.items.length, '{n} élément', '{n} éléments')}{#if preview.items.length - importable.length}{' · '}{tn(preview.items.length - importable.length, '{n} non importable ou déjà présent', '{n} non importables ou déjà présents')}{/if}
            </p>
            {#if preview.truncated}<p class="small warn">{t('Seuls les premiers éléments sont lus (2 000 fichiers ou 5 000 lignes au plus).')}</p>{/if}
          </div>
          {#if preview.items.length}
            <label class="check">
              <input type="checkbox" checked={allChosen} disabled={!importable.length} onchange={(e) => toggleAll(e.currentTarget.checked)} />
              <span>{t('Tout sélectionner')}</span>
            </label>
            <ul class="items" aria-label={t('Éléments à importer')}>
              {#each preview.items as i (i.key)}
                <li class="item">
                  <label class="check">
                    <input type="checkbox" checked={chosen.has(i.key)} disabled={!!i.error || !!i.existing} onchange={(e) => toggle(i.key, e.currentTarget.checked)} />
                    <!-- Titles read from the files: plain text, never trusted. -->
                    <span class="col tight">
                      <span class="name">{i.title}</span>
                      {#if i.error}<span class="err small">{i.error}</span>
                      {:else if i.existing}<span class="faint small">{t('Déjà importée')}</span>
                      {:else}<span class="faint small">{details(i)}</span>{/if}
                    </span>
                  </label>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="small muted">{t('Aucune transcription dans ce dossier.')}</p>
          {/if}
          <label class="col">
            <span class="small muted">{t('Projet')}</span>
            <select class="input" bind:value={project} aria-label={t('Projet des réunions importées')}>
              <option value="">{t('Sans projet')}</option>
              {#each pickable(projects.list) as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
            </select>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={confidential} />
            <span>{t('Confidentielles')}<span class="faint small">{' — '}{t('aucun appel à une IA qui quitte l’ordinateur')}</span></span>
          </label>
          <p class="faint small">{t('Les fichiers sont lus sur cet ordinateur, ni copiés ni modifiés. Les réunions n’ont pas d’audio. Les comptes rendus sont rédigés quand vous les demandez.')}</p>
          {#if error}<p class="err small" role="alert">{error}</p>{/if}
          <div class="row actions">
            <button type="button" class="btn" onclick={closeTranscriptBatch}>{t('Annuler')}</button>
            <button type="submit" class="btn primary" disabled={busy || chosen.size === 0}>
              {chosen.size ? tn(chosen.size, 'Importer {n} réunion', 'Importer {n} réunions') : t('Importer')}
            </button>
          </div>
        </form>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(560px, calc(100vw - 32px)); padding: 22px 22px 18px; border: 1px solid var(--line); border-radius: 16px; background: var(--surface); color: var(--text); box-shadow: var(--shadow); }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  .body, form { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: var(--fs-h3); }
  .card { display: flex; flex-direction: column; gap: 3px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 12px; background: var(--surface-2); }
  .mtitle { font-weight: 600; }
  .name { overflow-wrap: anywhere; }
  .col { display: flex; flex-direction: column; gap: 6px; }
  .tight { gap: 1px; }
  .check { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .items { list-style: none; margin: 0; padding: 4px 0; max-height: 260px; overflow-y: auto; border: 1px solid var(--line); border-radius: 12px; }
  .item { display: flex; flex-direction: column; gap: 2px; padding: 6px 12px; }
  .item + .item { border-top: 1px solid var(--line); }
  .err { color: var(--err); }
  .warn { color: var(--warn, var(--err)); }
  .actions { justify-content: flex-end; gap: 8px; margin-top: 6px; flex-wrap: wrap; }
</style>
