<script lang="ts">
  // Links a project root or a note folder to a folder on disk (#1245), opened from the notes tree
  // (« Synchroniser avec un dossier… »). Picks the folder (the system's picker in the app, a path
  // elsewhere), shows what the core read of it (names and sizes only) and, for a git repository,
  // that the notes written there may be published by the user's own tools. Refused, with the
  // core's reasons, for a confidential project and a place inside or holding a linked one.
  import { api, isTauri } from '../api';
  import { t, tn } from '../i18n.svelte';
  import { linkBlocker } from '../memoSync';
  import { closeMemoSync, memoSync, memoSyncDialog, putLink } from '../memoSync.svelte';
  import { memoFolders } from '../memoFolders.svelte';
  import { projects } from '../projects.svelte';
  import { toast } from '../ui.svelte';
  import type { MemoSyncPreview } from '../types';

  let el: HTMLDialogElement | undefined = $state();
  let path = $state('');
  let preview = $state<MemoSyncPreview | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const target = $derived(memoSyncDialog.target);
  const blocked = $derived(target ? linkBlocker(target, memoSync.links, memoFolders.tree.folders, projects.list) : null);

  $effect(() => {
    if (target && el && !el.open) {
      path = '';
      preview = null;
      error = null;
      el.showModal();
    } else if (!target && el?.open) el.close();
  });

  const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

  async function inspect(dir: string) {
    busy = true;
    error = null;
    try {
      preview = await api.inspectMemoSyncFolder(dir);
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  async function pick() {
    error = null;
    try {
      const dir = await api.pickMemoSyncFolder();
      if (dir) await inspect(dir);
    } catch (e) {
      error = message(e);
    }
  }

  async function link() {
    if (!target || !preview || busy || blocked) return;
    busy = true;
    error = null;
    try {
      const l = await api.linkMemoFolder(preview.dir, target.folderId !== null ? { folderId: target.folderId } : { projectId: target.projectId ?? undefined });
      putLink(l);
      toast(t('« {name} » est synchronisé avec {dir}.', { name: target.name, dir: l.dir }));
      closeMemoSync();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); closeMemoSync(); }} aria-labelledby="memo-sync-title" data-memo-sync-dialog>
  {#if target}
    <div class="body">
      <h2 id="memo-sync-title">{t('Synchroniser « {name} » avec un dossier', { name: target.name })}</h2>
      <p class="small">{t('Chaque note devient un fichier Markdown de ce dossier, et chaque fichier Markdown du dossier devient une note. Ce que vous modifiez d’un côté est reporté de l’autre.')}</p>
      <p class="faint small">{t('Une note modifiée des deux côtés garde les deux versions. Un fichier supprimé met sa note à la corbeille. Les notes confidentielles ne sont jamais écrites dans le dossier.')}</p>
      {#if blocked}
        <p class="err small" role="alert">{blocked}</p>
        <div class="row actions">
          <button type="button" class="btn primary" onclick={closeMemoSync}>{t('Fermer')}</button>
        </div>
      {:else if !preview}
        {#if isTauri}
          <div class="row actions">
            <button type="button" class="btn" onclick={closeMemoSync}>{t('Annuler')}</button>
            <button type="button" class="btn primary" disabled={busy} onclick={pick}>{t('Choisir un dossier…')}</button>
          </div>
        {:else}
          <form class="col" onsubmit={(e) => { e.preventDefault(); if (path.trim()) void inspect(path.trim()); }}>
            <label class="col">
              <span class="small muted">{t('Chemin du dossier')}</span>
              <input class="input" bind:value={path} placeholder="/home/…/Coffre" aria-label={t('Chemin du dossier')} />
            </label>
            {#if error}<p class="err small" role="alert">{error}</p>{/if}
            <div class="row actions">
              <button type="button" class="btn" onclick={closeMemoSync}>{t('Annuler')}</button>
              <button type="submit" class="btn primary" disabled={!path.trim() || busy}>{t('Continuer')}</button>
            </div>
          </form>
        {/if}
        {#if isTauri && error}<p class="err small" role="alert">{error}</p>{/if}
      {:else}
        <div class="card">
          <p class="mtitle name">{preview.name}</p>
          <p class="small muted mono name">{preview.dir}</p>
          <p class="small muted">
            {tn(preview.notes, '{n} fichier Markdown', '{n} fichiers Markdown')}{#if preview.truncated}{' · '}{t('dossier trop grand : seuls les premiers fichiers sont comptés')}{/if}
          </p>
        </div>
        {#if preview.git}
          <div class="git" role="note" data-memo-sync-git>
            <p class="small">{t('Ce dossier est suivi par git : les notes écrites ici peuvent être publiées par vos propres outils (commit, push). Les notes confidentielles n’y sont jamais écrites.')}</p>
            <p class="small muted">{t('Khairan ne lance jamais git. Ce qu’il retire du dossier peut rester dans l’historique du dépôt.')}</p>
          </div>
        {/if}
        {#if error}<p class="err small" role="alert">{error}</p>{/if}
        <div class="row actions">
          <button type="button" class="btn" onclick={() => { preview = null; error = null; }}>{t('Changer de dossier')}</button>
          <button type="button" class="btn" onclick={closeMemoSync}>{t('Annuler')}</button>
          <button type="button" class="btn primary" disabled={busy} onclick={link}>{t('Synchroniser')}</button>
        </div>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(520px, calc(100vw - 32px)); padding: 22px 22px 18px; border: 1px solid var(--line); border-radius: 16px; background: var(--surface); color: var(--text); box-shadow: var(--shadow); }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  .body, form { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: var(--fs-h3); overflow-wrap: anywhere; }
  .card { display: flex; flex-direction: column; gap: 3px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 12px; background: var(--surface-2); }
  .mtitle { font-weight: 600; }
  .name { overflow-wrap: anywhere; }
  .mono { font-family: var(--mono); font-size: var(--fs-micro); }
  .col { display: flex; flex-direction: column; gap: 6px; }
  .git { display: flex; flex-direction: column; gap: 4px; padding: 10px 12px; border-radius: 10px; border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent); background: var(--warn-soft); }
  .err { color: var(--err-text); }
  .actions { justify-content: flex-end; margin-top: 4px; flex-wrap: wrap; }
</style>
