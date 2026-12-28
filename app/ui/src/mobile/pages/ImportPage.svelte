<script lang="ts">
  // « Importer des notes » (#1531): how to get them out of the other app, the files, what they hold, where
  // they go, then the result.
  import { onMount, untrack } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { folderKey, placeOf, rootKey } from '../../lib/memoFolders';
  import { memoFolders, readPlaceOptions, showFolder, showRoot, useFolders } from '../../lib/memoFolders.svelte';
  import { projects } from '../../lib/projects.svelte';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import NavBar from '../components/NavBar.svelte';
  import Row from '../components/Row.svelte';
  import { nav, restart, type Entry } from '../nav.svelte';
  import { tn } from '../numbers';
  import { choose, importing, start, stop } from '../notesImport.svelte';
  import { place } from '../place.svelte';
  import { nearEnd } from '../seen';
  import { isAndroid } from '../system.svelte';

  let { entry, project = null, folder = null }: { entry: Entry; project?: number | null; folder?: number | null } = $props();
  let input = $state<HTMLInputElement>();
  /** What the core reads. An iPhone told of it opens the files; else it asks first between photos and files. Android's own
      chooser opens the files already, and could refuse a kind it does not know. */
  const kinds = isAndroid ? undefined : '.md,.markdown,.txt,.zip';
  const step = $derived(importing.step);

  /** Where the notes go: where the list was, unless chosen otherwise. */
  let to = $state(untrack(() => (folder !== null ? folderKey(folder) : rootKey(project))));
  const target = $derived(placeOf(to, memoFolders.tree));
  const projectId = $derived(target?.folderId != null ? (memoFolders.tree.folders.find((f) => f.id === target.folderId)?.project_id ?? null) : (target?.projectId ?? null));
  const folderName = $derived(target?.folderId != null ? memoFolders.tree.folders.find((f) => f.id === target.folderId)?.name : undefined);
  const projectOf = $derived(projects.list.find((p) => p.id === projectId));
  const locked = $derived(!!projectOf?.confidential);
  let wanted = $state(false);
  const confidential = $derived(wanted || locked);

  onMount(() => {
    const letGo = [useFolders(), importing.show()];
    return () => letGo.forEach((off) => off());
  });

  async function pickPlace() {
    const options = (await readPlaceOptions()).map((o) => ({ value: o.value, label: `${'\u00a0\u00a0\u00a0'.repeat(o.depth)}${o.label ?? t('Sans projet')}` }));
    const value = await selectDialog({ title: t('Où les ranger ?'), label: t('Destination'), options, value: to });
    if (value !== null && placeOf(value, memoFolders.tree)) to = value;
  }

  function picked() {
    const files = [...(input?.files ?? [])];
    // The same files chosen again are a change.
    if (input) input.value = '';
    void choose(files);
  }

  // A long list is drawn as it is reached.
  const PAGE = 60;
  let listed = $state(false);
  let notes = $state(PAGE);
  let refused = $state(PAGE);
  $effect(() => {
    if (step.at === 'preview' || step.at === 'start') untrack(() => ((listed = false), (notes = PAGE), (refused = PAGE)));
  });
  const readable = $derived(step.at === 'preview' ? step.found.items.filter((i) => !i.error && i.existing === null) : []);
  const unreadable = $derived(
    step.at === 'preview' ? step.found.items.filter((i) => i.error).map((i) => ({ name: i.key, why: i.error })) : step.at === 'done' ? step.outcome.failed.map((f) => ({ name: f.key, why: f.error })) : [],
  );

  /** The list of notes, where they went. */
  function seeThem() {
    place.tag = '';
    if (target?.folderId != null) showFolder(target.folderId);
    else showRoot(target?.projectId ?? null);
    restart(nav.tab);
    restart('notes');
    nav.instant = true;
    nav.tab = 'notes';
    importing.forget();
  }
  const newNotes = (n: number) => (n ? tn(n, '1 nouvelle note', '{n} nouvelles notes') : t('Aucune nouvelle note'));
  const share = $derived(step.at === 'reading' || step.at === 'importing' ? (step.total ? Math.min(1, step.done / step.total) : 0) : 0);
</script>

{#snippet bar(what: string)}
  <span class="bar" role="progressbar" aria-label={what} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(share * 100)}><i style:width="{share * 100}%"></i></span>
{/snippet}

{#snippet cannot()}
  {#if unreadable.length}
    <h2 class="st">{tn(unreadable.length, '1 fichier illisible', '{n} fichiers illisibles')}</h2>
    <ul class="plain cd text" data-unreadable>
      {#each unreadable.slice(0, refused) as f, i (i)}<li><b>{f.name}</b><span>{f.why}</span></li>{/each}
    </ul>
    {#if unreadable.length > refused}<div use:nearEnd={() => (refused += PAGE)} style="height: 1px"></div>{/if}
  {/if}
{/snippet}

<NavBar {entry} />
<h1 class="t1 inner">{t('Importer des notes')}</h1>
<input bind:this={input} type="file" accept={kinds} multiple hidden onchange={picked} data-pick="notes" />

{#if step.at === 'start'}
  <h2 class="st">{isAndroid ? t('Depuis Samsung Notes') : t('Depuis Notes d’Apple')}</h2>
  <div class="cd text">
    {#if isAndroid}
      <p>{t('Ouvrez une note et, dans son menu (les trois points), enregistrez-la comme fichier texte.')}</p>
      <p>{t('Les images et l’écriture à la main ne viennent pas avec.')}</p>
    {:else}
      <p>{t('Ouvrez une note, touchez le bouton Partager, puis « Exporter au format Markdown ». Enregistrez-la dans Fichiers.')}</p>
      <p>{t('Si vous obtenez un dossier, compressez-le dans Fichiers, puis choisissez le fichier .zip.')}</p>
    {/if}
  </div>
  <h2 class="st">{t('Depuis une autre app')}</h2>
  <div class="cd text">
    <p>{t('Choisissez ses fichiers .txt ou .md, ou un fichier .zip qui les contient.')}</p>
    <p>{t('Les fichiers d’un export de Khairan se rechargent aussi ici.')}</p>
  </div>
  <button type="button" class="bt pri big wide" onclick={() => input?.click()}>{t('Choisir les fichiers')}</button>
{:else if step.at === 'reading'}
  <div class="cd model" aria-live="polite">
    <b>{t('Lecture des fichiers…')}</b>
    {@render bar(t('Lecture des fichiers…'))}
    <button type="button" class="bt" onclick={importing.forget}>{t('Annuler')}</button>
  </div>
{:else if step.at === 'preview'}
  {@const found = step.found}
  <div class="cd text first" role="status">
    <p><b class="big-count">{newNotes(found.new_count)}</b></p>
    {#if found.existing_count}<p>{tn(found.existing_count, '1 note est déjà là', '{n} notes sont déjà là')}</p>{/if}
    {#if found.truncated}<p>{t('Il y en a trop d’un coup : toutes n’ont pas été lues.')}</p>{/if}
  </div>
  {#if found.new_count}
    <div class="cd">
      <Row icon="notes" label={listed ? t('Masquer la liste') : t('Voir la liste')} onclick={() => (listed = !listed)} />
    </div>
    {#if listed}
      <ul class="plain cd text" data-found>
        {#each readable.slice(0, notes) as item, i (i)}<li><b>{item.title || item.key}</b></li>{/each}
      </ul>
      {#if readable.length > notes}<div use:nearEnd={() => (notes += PAGE)} style="height: 1px"></div>{/if}
    {/if}
  {/if}
  {@render cannot()}
  {#if found.new_count}
    <h2 class="st">{t('Où les ranger ?')}</h2>
    <div class="cd">
      <Row icon="folder" label={t('Destination')} value={folderName ?? projectOf?.name ?? t('Sans projet')} more onclick={() => void pickPlace().catch(toastError)} />
      <Row icon="lock" label={t('Confidentielles')} sub={locked ? t('Leur projet est confidentiel') : t('Ni synchronisées, ni envoyées à une IA')} checked={confidential} disabled={locked} onclick={() => (wanted = !wanted)} />
    </div>
    <button type="button" class="bt pri big wide" onclick={() => void start({ projectId: target?.folderId != null ? null : (target?.projectId ?? null), folderId: target?.folderId ?? null, confidential })}>{tn(found.new_count, 'Importer 1 note', 'Importer {n} notes')}</button>
  {/if}
  <button type="button" class="bt big wide" onclick={() => input?.click()}>{t('Choisir d’autres fichiers')}</button>
{:else if step.at === 'importing'}
  <div class="cd model" aria-live="polite">
    <div class="line"><b>{t('Import en cours')}</b><span>{t('{done} sur {total}', { done: step.done, total: step.total })}</span></div>
    {@render bar(t('Import en cours'))}
    <button type="button" class="bt" disabled={step.stopping} onclick={stop}>{t('Arrêter')}</button>
  </div>
  <p class="pp said">{t('Laissez Khairan ouvert. Ce qui est déjà importé reste.')}</p>
{:else}
  {@const n = step.outcome.created.length}
  <div class="cd text first" role="status">
    <p><b class="big-count">{n ? tn(n, '1 note importée', '{n} notes importées') : t('Aucune note importée')}</b></p>
    {#if step.outcome.existing}<p>{tn(step.outcome.existing, '1 note était déjà là', '{n} notes étaient déjà là')}</p>{/if}
    {#if step.stopped}<p>{t('Import arrêté. Choisissez les mêmes fichiers pour avoir le reste.')}</p>{/if}
  </div>
  {@render cannot()}
  <button type="button" class="bt pri big wide" onclick={seeThem}>{t('Voir les notes')}</button>
  <button type="button" class="bt big wide" onclick={importing.forget}>{t('Importer d’autres fichiers')}</button>
{/if}

<style>
  .first { margin-top: 18px; }
  .text { padding: 14px 16px; }
  .text p, .text li { margin: 0; border: 0; font-size: 1.55rem; line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
  .text p + p, .text li + li { margin-top: 10px; }
  .text b { color: var(--text); }
  .text li b, .text li span { display: block; }
  :global([data-app='phone']) ul.text > li + li { border-top: 0; }
  .big-count { font-size: 1.85rem; }
  .said { margin-top: 13px; }
  .model { margin-top: 18px; padding: 16px; font-size: 1.65rem; }
  .line { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 14px; line-height: 1.4; }
  .line span { color: var(--text-2); font-variant-numeric: tabular-nums; }
  .bar { display: block; height: 6px; margin-top: 11px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms; }
  .model .bt { margin-top: 13px; }
</style>
