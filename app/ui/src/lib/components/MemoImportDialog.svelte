<script lang="ts">
  // Note import dialog (issue #1096): imports Markdown/text files, folders (Obsidian vaults, Apple
  // Notes Markdown exports, Bear / Notion / Joplin exports) or `.zip` archives. Previews every note,
  // converted links, unresolved links, attachments, already-imported items and errors before writing
  // anything. The destination (a folder at any depth, a project's root or « Sans projet », picked in
  // the same tree as the sidebar's: #1243) and confidentiality apply to all selected notes.
  import { api, isTauri } from '../api';
  import { navigate } from '../router.svelte';
  import { closeMemoImport, memoImport, openMemoImportPath, pickMemoImport } from '../memoImport.svelte';
  import { loadProjects, projects } from '../projects.svelte';
  import { loadFolders, memoFolders } from '../memoFolders.svelte';
  import { folderKey, placeOf, placeOptions, rootKey } from '../memoFolders';
  import { shortDate } from '../format';
  import { toast } from '../ui.svelte';
  import { t, tn } from '../i18n.svelte';
  import type { MemoImportItem, MemoImportOutcome } from '../types';

  let el: HTMLDialogElement | undefined = $state();
  let path = $state('');
  let chosen = $state<Set<string>>(new Set());
  /** The destination's option value (`p:<id>`, `p:none` or `f:<id>`). */
  let place = $state(rootKey(null));
  let confidential = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let outcome = $state<MemoImportOutcome | null>(null);

  const preview = $derived(memoImport.preview);
  const importable = $derived((preview?.items ?? []).filter((i) => !i.error && i.existing === null));
  const allChosen = $derived(importable.length > 0 && importable.every((i) => chosen.has(i.key)));
  // Every place of the tree, archived projects left out; a destination gone meanwhile (a folder
  // deleted, a project archived) falls back to « Sans projet ».
  const places = $derived(placeOptions(memoFolders.tree, projects.list));
  const chosenPlace = $derived(places.some((o) => o.value === place) ? place : rootKey(null));
  const dest = $derived(placeOf(chosenPlace, memoFolders.tree) ?? { projectId: null, folderId: null });
  /** A confidential project makes its notes confidential, whatever is ticked. */
  const secretDest = $derived(dest.projectId !== null && !!projects.list.find((p) => p.id === dest.projectId)?.confidential);

  $effect(() => {
    if (memoImport.open && el && !el.open) {
      error = null;
      outcome = null;
      el.showModal();
    } else if (!memoImport.open && el?.open) el.close();
  });

  // A new source inspected: select every importable note by default.
  $effect(() => {
    const p = memoImport.preview;
    if (!p) return;
    chosen = new Set(p.items.filter((i) => !i.error && i.existing === null).map((i) => i.key));
    const d = memoImport.dest;
    place = d.folderId !== null ? folderKey(d.folderId) : rootKey(d.projectId);
    confidential = false;
    error = null;
    outcome = null;
    void loadProjects();
    void loadFolders();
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

  function sourceLabel(src: 'file' | 'folder' | 'zip'): string {
    if (src === 'zip') return t('Archive .zip');
    if (src === 'file') return t('Fichier');
    return t('Dossier');
  }

  function itemDetails(i: MemoImportItem): string {
    const parts: string[] = [];
    if (i.created_at) parts.push(shortDate(i.created_at));
    if (i.tags.length) parts.push(tn(i.tags.length, '{n} étiquette', '{n} étiquettes'));
    if (i.links) parts.push(tn(i.links, '{n} lien converti', '{n} liens convertis'));
    if (i.unresolved_links) parts.push(tn(i.unresolved_links, '{n} lien non résolu', '{n} liens non résolus'));
    if (i.attachments) parts.push(tn(i.attachments, '{n} pièce jointe', '{n} pièces jointes'));
    return parts.join(' · ');
  }

  async function choosePath() {
    if (!path.trim()) return;
    await openMemoImportPath(path.trim());
  }

  async function submit() {
    if (!preview || busy || chosen.size === 0) return;
    busy = true;
    error = null;
    try {
      const keys = importable.filter((i) => chosen.has(i.key)).map((i) => i.key);
      // A folder gives the notes its project: the core takes it from there.
      const r = await api.importMemos(preview.path, keys, dest.folderId !== null ? { folderId: dest.folderId, confidential } : { projectId: dest.projectId, confidential });
      if (r.failed.length) {
        outcome = r;
      } else {
        closeMemoImport();
        if (r.created.length === 1) navigate(`/notes/${r.created[0]}`);
        else navigate('/notes');
      }
      if (r.created.length) toast(tn(r.created.length, '{n} note importée.', '{n} notes importées.'));
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); closeMemoImport(); }} aria-labelledby="memo-import-title">
  {#if memoImport.open}
    <div class="body">
      <h2 id="memo-import-title">{t('Importer des notes')}</h2>
      {#if outcome}
        <p role="status">
          {tn(outcome.created.length, '{n} note importée', '{n} notes importées')}{#if outcome.existing}{' · '}{tn(outcome.existing, '{n} déjà présente', '{n} déjà présentes')}{/if}
        </p>
        <p class="small muted">{tn(outcome.failed.length, '{n} élément n’a pas pu être importé :', '{n} éléments n’ont pas pu être importés :')}</p>
        <ul class="items">
          {#each outcome.failed as f (f.key)}
            <li class="item"><span class="name">{f.title}</span><span class="err small">{f.error}</span></li>
          {/each}
        </ul>
        <div class="row actions">
          <button type="button" class="btn primary" onclick={() => { closeMemoImport(); navigate('/notes'); }}>{t('Fermer')}</button>
        </div>
      {:else if !preview}
        <p class="small">{t('Un fichier Markdown ou texte (.md, .txt), un dossier (coffre Obsidian, export Notes Apple, Bear, Notion, Joplin) ou une archive .zip. Les liens entre notes importées et les pièces jointes sont conservés.')}</p>
        <p class="faint small">{t('Les fichiers sont lus sur cet ordinateur, sans appel d’IA. Les originaux ne sont pas modifiés.')}</p>
        {#if isTauri}
          <div class="row actions">
            <button type="button" class="btn" onclick={closeMemoImport}>{t('Annuler')}</button>
            <button type="button" class="btn" disabled={memoImport.reading} onclick={() => pickMemoImport(false)}>{t('Choisir un fichier ou .zip…')}</button>
            <button type="button" class="btn primary" disabled={memoImport.reading} onclick={() => pickMemoImport(true)}>{t('Choisir un dossier…')}</button>
          </div>
        {:else}
          <form class="col" onsubmit={(e) => { e.preventDefault(); void choosePath(); }}>
            <label class="col">
              <span class="small muted">{t('Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)')}</span>
              <input class="input" bind:value={path} placeholder="/home/…/Coffre" aria-label={t('Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)')} />
            </label>
            <div class="row actions">
              <button type="button" class="btn" onclick={closeMemoImport}>{t('Annuler')}</button>
              <button type="submit" class="btn primary" disabled={!path.trim() || memoImport.reading}>{t('Continuer')}</button>
            </div>
          </form>
        {/if}
      {:else}
        <form class="col" onsubmit={(e) => { e.preventDefault(); void submit(); }}>
          <div class="card">
            <p class="mtitle name">{preview.name}</p>
            <p class="small muted">
              {sourceLabel(preview.source)}{' · '}{tn(preview.new_count, '{n} nouvelle note', '{n} nouvelles notes')}{#if preview.existing_count}{' · '}{tn(preview.existing_count, '{n} déjà présente', '{n} déjà présentes')}{/if}{#if preview.error_count}{' · '}{tn(preview.error_count, '{n} non importable', '{n} non importables')}{/if}
            </p>
            {#if preview.links_converted || preview.unresolved_links || preview.attachments}
              <p class="small faint">
                {[
                  preview.links_converted ? tn(preview.links_converted, '{n} lien converti', '{n} liens convertis') : '',
                  preview.unresolved_links ? tn(preview.unresolved_links, '{n} lien non résolu', '{n} liens non résolus') : '',
                  preview.attachments ? tn(preview.attachments, '{n} pièce jointe', '{n} pièces jointes') : '',
                ].filter(Boolean).join(' · ')}
              </p>
            {/if}
            {#if preview.truncated}<p class="small warn">{t('Seuls les premiers fichiers sont lus (5 000 notes au plus).')}</p>{/if}
          </div>
          {#if preview.items.length}
            <label class="check">
              <input type="checkbox" checked={allChosen} disabled={!importable.length} onchange={(e) => toggleAll(e.currentTarget.checked)} />
              <span>{t('Tout sélectionner')}</span>
            </label>
            <ul class="items" aria-label={t('Notes à importer')}>
              {#each preview.items as i (i.key)}
                <li class="item">
                  <label class="check">
                    <input type="checkbox" checked={chosen.has(i.key)} disabled={!!i.error || i.existing !== null} onchange={(e) => toggle(i.key, e.currentTarget.checked)} />
                    <span class="col tight">
                      <span class="name">{i.title}</span>
                      {#if i.error}<span class="err small">{i.error}</span>
                      {:else if i.existing !== null}<span class="faint small">{t('Déjà importée')}</span>
                      {:else}<span class="faint small">{itemDetails(i) || i.key}</span>{/if}
                    </span>
                  </label>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="small muted">{t('Aucune note trouvée dans cet emplacement.')}</p>
          {/if}
          <label class="col">
            <span class="small muted">{t('Destination')}</span>
            <select class="input" value={chosenPlace} onchange={(e) => (place = e.currentTarget.value)} aria-label={t('Destination des notes importées')} data-memo-import-dest>
              {#each places as o (o.value)}<option value={o.value}>{'\u00a0\u00a0\u00a0'.repeat(o.depth)}{o.label ?? t('Sans projet')}</option>{/each}
            </select>
          </label>
          {#if dest.folderId !== null}<p class="faint small">{t('Les sous-dossiers de l’import sont recréés dans ce dossier.')}</p>{/if}
          <label class="check">
            <input type="checkbox" checked={confidential || secretDest} disabled={secretDest} onchange={(e) => (confidential = e.currentTarget.checked)} />
            <span>{t('Confidentielles')}<span class="faint small">{' — '}{secretDest ? t('comme toutes les notes de ce projet confidentiel') : t('aucun appel à une IA qui quitte l’ordinateur')}</span></span>
          </label>
          <p class="faint small">{t('Les fichiers sont lus sur cet ordinateur, sans appel d’IA. Les originaux ne sont pas modifiés.')}</p>
          {#if error}<p class="err small" role="alert">{error}</p>{/if}
          <div class="row actions">
            <button type="button" class="btn" onclick={closeMemoImport}>{t('Annuler')}</button>
            <button type="submit" class="btn primary" disabled={busy || chosen.size === 0}>
              {chosen.size ? tn(chosen.size, 'Importer {n} note', 'Importer {n} notes') : t('Importer')}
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
  .items { list-style: none; margin: 0; padding: 0; max-height: 220px; overflow: auto; border: 1px solid var(--line); border-radius: 10px; }
  .item { padding: 8px 10px; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 2px; }
  .item:last-child { border-bottom: 0; }
  .col { display: flex; flex-direction: column; gap: 6px; }
  .tight { gap: 1px; }
  .check { display: flex; align-items: flex-start; gap: 8px; cursor: pointer; }
  .check input { margin-top: 3px; }
  .warn { color: var(--amber); }
  .err { color: var(--red); }
  .actions { justify-content: flex-end; margin-top: 4px; }
</style>
