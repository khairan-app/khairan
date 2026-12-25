<script lang="ts">
  // « Par un dossier ou un dépôt git » (Settings › « Synchronisation », #1245): every link between the notes
  // tree and a folder on disk, its state and last pass, the files the last pass could not read or
  // write, what waits for the user (files gone at once, folder missing), and « Délier ». Links are made
  // here (« Choisir… »), from the notes tree (« Synchroniser avec un dossier… ») or at import.
  import { onMount } from 'svelte';
  import { t, tn } from '../../lib/i18n.svelte';
  import { dayLabel, time } from '../../lib/format';
  import { placeOf, placeOptions } from '../../lib/memoFolders';
  import { linkBlocker, linkOf, linkTargetLabel, syncStatus, syncWord } from '../../lib/memoSync';
  import { loadMemoSync, memoSync, openMemoSync, unlinkMemoSync, useMemoSync } from '../../lib/memoSync.svelte';
  import { loadFolders, memoFolders, useFolders } from '../../lib/memoFolders.svelte';
  import { loadProjects, projects } from '../../lib/projects.svelte';
  import type { MemoSyncLink } from '../../lib/types';
  import { refocusList, selectDialog, toast } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import MemoSyncBanner from '../../lib/components/MemoSyncBanner.svelte';
  import SyncWay from './SyncWay.svelte';

  onMount(() => useMemoSync());
  onMount(() => useFolders());
  onMount(() => void loadProjects());

  const when = (iso: string) => `${dayLabel(iso)} · ${time(iso)}`;
  /** Left as it is here, though nothing is wrong: another computer keeps it, or the devices are to be in step first. */
  const isIdle = (l: MemoSyncLink) => l.waiting || (l.state === 'paused_elsewhere' && l.kept_by !== null);

  /** « Choisir… »: which project or note folder, then its folder on disk, in the dialog of the notes tree. */
  async function choose() {
    // Read again: clicked as soon as the page opens, what is already linked would still be offered.
    await Promise.all([loadMemoSync(), loadFolders(), loadProjects()]);
    const options = placeOptions(memoFolders.tree, projects.list).map((o) => ({
      value: o.value,
      label: `${'\u00a0\u00a0\u00a0'.repeat(o.depth)}${o.label ?? t('Sans projet')}`,
      disabled: linkOf(memoSync.links, o) !== null || linkBlocker(o, memoSync.links, memoFolders.tree.folders, projects.list) !== null,
    }));
    if (options.every((o) => o.disabled)) {
      toast(t('Aucun projet ni dossier de notes à synchroniser : créez-en un d’abord.'));
      return;
    }
    const value = await selectDialog({
      title: t('Que voulez-vous garder dans un dossier ?'),
      message: t('Un projet, avec toutes ses notes, ou un seul dossier de notes. Vous choisirez ensuite le dossier du disque.'),
      label: t('Projet ou dossier de notes'),
      options,
      confirm: t('Continuer'),
    });
    const place = value ? placeOf(value, memoFolders.tree) : null;
    if (place) openMemoSync({ ...place, name: options.find((o) => o.value === value)!.label.trim() });
  }

  async function unlink(l: MemoSyncLink) {
    // « Délier » went with its link: the focus goes back to « Choisir… ».
    if (await unlinkMemoSync(l)) await refocusList(document.getElementById('sync-folder'), 'button', 0);
  }
</script>

<SyncWay id="sync-folder" title={t('Par un dossier ou un dépôt git')} what={t('Des fichiers Markdown que vous pouvez ouvrir partout.')} used={memoSync.links.length > 0}>
  {#snippet control()}
    <button type="button" class="btn" onclick={choose} aria-describedby="sync-folder-title">{t('Choisir…')}</button>
  {/snippet}
  <p class="about">{t('Projets et dossiers de notes gardés en accord avec un dossier sur le disque : chaque note y est un fichier Markdown. Khairan ne lance jamais git et n’y écrit jamais une note confidentielle.')}</p>

  {#each memoSync.links as l (l.id)}
    {@const status = syncStatus(l)}
    {@const target = linkTargetLabel(l, memoFolders.tree, projects.list)}
    <section class="link" aria-label={target} data-memo-sync-link={l.id}>
      <div class="row head">
        <Icon name="link2" size={16} />
        <span class="target grow ellipsis" title={target}>{target}</span>
        <span class="state {isIdle(l) ? 'idle' : status.tone}">{syncWord(l)}</span>
        <button type="button" class="btn sm" onclick={() => unlink(l)} aria-label={t('Délier {dir}', { dir: l.dir })}>{t('Délier')}</button>
      </div>
      <p class="dir mono small" title={l.dir}>{l.dir}</p>
      <!-- What the banner says of a folder that another computer keeps is not said twice. -->
      {#if !isIdle(l)}<p class="small muted">{status.text}</p>{/if}
      <p class="small faint">
        {l.last_sync_at ? t('Dernière synchronisation : {when}', { when: when(l.last_sync_at) }) : t('Pas encore synchronisé')}{' · '}{tn(l.files, '{n} fichier', '{n} fichiers')}
      </p>
      {#if l.git}<p class="small faint">{t('Dans un dépôt git : son historique peut garder ce que Khairan retire du dossier.')}</p>{/if}
      <MemoSyncBanner link={l} whole />
      {#if l.file_errors.length}
        <details class="errors">
          <summary class="small">{tn(l.file_errors.length, '{n} fichier en erreur', '{n} fichiers en erreur')}</summary>
          <ul>
            {#each l.file_errors as fe (fe.path)}<li class="small"><span class="mono">{fe.path}</span> — {fe.error}</li>{/each}
          </ul>
        </details>
      {/if}
    </section>
  {:else}
    {#if memoSync.loaded}<p class="none">{t('Aucun dossier synchronisé. « Synchroniser avec un dossier… », dans l’arbre des notes, fait la même chose que « Choisir… ».')}</p>{/if}
  {/each}
</SyncWay>

<style>
  .about, .none { margin-top: 10px; font-size: var(--fs-meta); line-height: 1.5; color: var(--text-2); }
  .link { margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 6px; }
  .head { gap: 8px; }
  .head > :global(.icon:first-child) { color: var(--accent-text); }
  .target { font-weight: 600; }
  .mono { font-family: var(--mono); font-size: var(--fs-micro); overflow-wrap: anywhere; }
  .dir { color: var(--text-2); }
  .state { font-size: var(--fs-micro); font-weight: 600; padding: 1px 8px; border-radius: var(--r-pill, 999px); white-space: nowrap; }
  .state.ok { background: var(--ok-soft); color: var(--ok-text); }
  .state.idle { background: var(--surface-3); color: var(--text-2); }
  .state.warn { background: var(--warn-soft); color: var(--warn-text); }
  .state.error { background: var(--err-soft); color: var(--err-text); }
  .errors summary { cursor: pointer; color: var(--text-2); }
  .errors ul { margin: 6px 0 0; padding-left: 18px; display: flex; flex-direction: column; gap: 3px; color: var(--text-2); }
</style>
