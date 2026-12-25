<script lang="ts">
  // Settings › « Dossiers synchronisés » (#1245): every link between the notes tree and a folder on
  // disk, its state and last pass, the files the last pass could not read or write, what waits for
  // the user (files gone at once, folder missing), and « Délier ». Links are made from the notes
  // tree (« Synchroniser avec un dossier… ») or at import.
  import { onMount } from 'svelte';
  import { t, tn } from '../../lib/i18n.svelte';
  import { dayLabel, time } from '../../lib/format';
  import { linkTargetLabel, syncStatus } from '../../lib/memoSync';
  import { memoSync, unlinkMemoSync, useMemoSync } from '../../lib/memoSync.svelte';
  import { memoFolders, useFolders } from '../../lib/memoFolders.svelte';
  import { loadProjects, projects } from '../../lib/projects.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import MemoSyncBanner from '../../lib/components/MemoSyncBanner.svelte';

  onMount(() => useMemoSync());
  onMount(() => useFolders());
  onMount(() => void loadProjects());

  const when = (iso: string) => `${dayLabel(iso)} · ${time(iso)}`;
</script>

<p class="intro muted">{t('Projets et dossiers de notes gardés en accord avec un dossier sur le disque : chaque note y est un fichier Markdown. Khairan ne lance jamais git et n’y écrit jamais une note confidentielle.')}</p>

<div class="list">
  {#each memoSync.links as l (l.id)}
    {@const status = syncStatus(l)}
    {@const target = linkTargetLabel(l, memoFolders.tree, projects.list)}
    <section class="link card" aria-label={target} data-memo-sync-link={l.id}>
      <div class="row head">
        <Icon name="link2" size={16} />
        <span class="target grow ellipsis" title={target}>{target}</span>
        <span class="state {status.tone}">{status.tone === 'ok' ? (l.state === 'syncing' ? t('Première synchronisation…') : t('À jour')) : status.tone === 'warn' ? t('À vérifier') : t('Erreur')}</span>
        <button type="button" class="btn sm" onclick={() => unlinkMemoSync(l)} aria-label={t('Délier {dir}', { dir: l.dir })}>{t('Délier')}</button>
      </div>
      <p class="dir mono small" title={l.dir}>{l.dir}</p>
      <p class="small muted">{status.text}</p>
      <p class="small faint">
        {l.last_sync_at ? t('Dernière synchronisation : {when}', { when: when(l.last_sync_at) }) : t('Pas encore synchronisé')}{' · '}{tn(l.files, '{n} fichier', '{n} fichiers')}
      </p>
      {#if l.git}<p class="small faint">{t('Dans un dépôt git : son historique peut garder ce que Khairan retire du dossier.')}</p>{/if}
      <MemoSyncBanner link={l} />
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
    {#if memoSync.loaded}
      <div class="empty"><Icon name="link2" size={28} /><p>{t('Aucun dossier synchronisé. Choisissez « Synchroniser avec un dossier… » dans l’arbre des notes.')}</p></div>
    {/if}
  {/each}
</div>

<style>
  .intro { margin: 20px 0 16px; line-height: 1.5; }
  .list { display: flex; flex-direction: column; gap: 12px; margin-bottom: 14px; }
  .link { padding: 14px 16px; display: flex; flex-direction: column; gap: 6px; }
  .head { gap: 8px; }
  .head > :global(.icon:first-child) { color: var(--accent-text); }
  .target { font-weight: 600; }
  .mono { font-family: var(--mono); font-size: var(--fs-micro); overflow-wrap: anywhere; }
  .dir { color: var(--text-2); }
  .state { font-size: var(--fs-micro); font-weight: 600; padding: 1px 8px; border-radius: var(--r-pill, 999px); white-space: nowrap; }
  .state.ok { background: var(--ok-soft); color: var(--ok-text); }
  .state.warn { background: var(--warn-soft); color: var(--warn-text); }
  .state.error { background: var(--err-soft); color: var(--err-text); }
  .errors summary { cursor: pointer; color: var(--text-2); }
  .errors ul { margin: 6px 0 0; padding-left: 18px; display: flex; flex-direction: column; gap: 3px; color: var(--text-2); }
</style>
