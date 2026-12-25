<script lang="ts">
  // « Notes »: the pinned ones, then the most recent first, in the place chosen (a project, a folder, a tag).
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { folderPath } from '../../lib/memoFolders';
  import { memoFolders, notesPlace, useFolders } from '../../lib/memoFolders.svelte';
  import { pickable, projects } from '../../lib/projects.svelte';
  import { memoTags } from '../../lib/tags';
  import type { MemoFilter } from '../../lib/types';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NoteLine from '../components/NoteLine.svelte';
  import { grouped, period, whenIn } from '../days';
  import { push } from '../nav.svelte';
  import { writeNote } from '../noteActions';
  import { NoteList } from '../noteList.svelte';
  import { place } from '../place.svelte';
  import { tn } from '../numbers';
  import { nearEnd } from '../seen';
  import { sheets } from '../sheets.svelte';
  import { speech } from '../speech.svelte';
  import { watch } from '../watch.svelte';

  const list = new NoteList();
  const everything = $derived(notesPlace.project === 'all' && notesPlace.folder === null && !place.tag);
  const folder = $derived(notesPlace.folder === null ? '' : folderPath(memoFolders.tree.folders, notesPlace.folder).join(' › '));
  const groups = $derived(grouped(list.notes, (m) => period(m.updated_at)));

  $effect(() => {
    const f: MemoFilter = {};
    if (notesPlace.folder !== null) f.folderId = notesPlace.folder;
    else if (notesPlace.project === 'none') f.noProject = true;
    else if (notesPlace.project !== 'all') f.projectId = Number(notesPlace.project);
    if (place.tag) f.tag = place.tag;
    untrack(() => void list.load(f));
  });

  const readTags = () => void api.listTags().then((l) => (place.tags = memoTags(l)), () => {});
  onMount(() => {
    readTags();
    let soon: ReturnType<typeof setTimeout> | undefined;
    const offs = [
      useFolders(),
      onEvent('steno://memos', (ev) => {
        list.changed(ev);
        if (ev.change === 'body') return;
        clearTimeout(soon);
        soon = setTimeout(readTags, 300);
      }),
    ];
    return () => {
      for (const off of offs) off();
      clearTimeout(soon);
      list.stop();
    };
  });

  function all() {
    notesPlace.project = 'all';
    notesPlace.folder = null;
    place.tag = '';
  }
  /** A second tap on a chip takes its filter away. */
  function only(project: string) {
    const on = notesPlace.project === project && notesPlace.folder === null;
    all();
    if (!on) notesPlace.project = project;
  }
  function onlyTag(tag: string) {
    const on = place.tag === tag;
    all();
    if (!on) place.tag = tag;
  }
  const write = () =>
    writeNote(notesPlace.folder !== null ? { folder: notesPlace.folder } : /^\d+$/.test(notesPlace.project) ? { project: Number(notesPlace.project) } : {});
</script>

<div class="pg-top">
  <h1 class="t1">{t('Notes')}</h1>
  <div class="rbs">
    <button type="button" class="rb tap" aria-label={t('Dossiers')} onclick={() => (sheets.folders = true)}><Ico name="folder" size={21} stroke={1.8} /></button>
    <button type="button" class="rb full tap" aria-label={t('Nouvelle note')} onclick={write}><Ico name="notes" size={21} stroke={1.8} /></button>
  </div>
</div>
<button type="button" class="srch tap" onclick={() => push({ kind: 'search', of: 'memo' })}><Ico name="search" size={19} stroke={1.9} />{t('Rechercher dans les notes')}</button>

{#if !everything || list.notes.length || list.pinned.length}
  <div class="cps" role="group" aria-label={t('Filtrer les notes')}>
    <button type="button" class="cp f tap" class:on={everything} aria-pressed={everything} onclick={all}>{t('Toutes')}</button>
    {#if folder}<button type="button" class="cp f tap on" aria-pressed="true" onclick={all}><Ico name="folder" size={15} stroke={1.8} /><span>{folder}</span></button>{/if}
    {#if notesPlace.project === 'none'}<button type="button" class="cp f tap on" aria-pressed="true" onclick={all}>{t('Sans projet')}</button>{/if}
    {#each pickable(projects.list, Number(notesPlace.project)) as p (p.id)}
      {@const on = notesPlace.project === String(p.id) && !folder}
      <button type="button" class="cp f tap" class:on aria-pressed={on} onclick={() => only(String(p.id))}><Ico name="project" size={15} stroke={1.8} /><span>{p.name}</span></button>
    {/each}
    {#each place.tags as x (x.tag)}
      <button type="button" class="cp f tap" class:on={place.tag === x.tag} aria-pressed={place.tag === x.tag} onclick={() => onlyTag(x.tag)}><Ico name="tag" size={15} stroke={1.8} /><span>{x.tag}</span></button>
    {/each}
  </div>
{/if}

{#if watch.now?.notes}
  <div class="inf"><Ico name="watch" size={19} /><p>{tn(watch.now.notes, 'Une note dite à votre montre arrive.', '{n} notes dites à votre montre arrivent.')} {speech.missing ? t('Il manque le modèle qui écrit leur texte.') : t('Le texte est écrit sur ce téléphone.')}</p></div>
{/if}
{#if !list.loaded}
  <Late />
{:else if !list.notes.length && !list.pinned.length}
  {#if everything}
    <Empty icon="notes" title={t('Aucune note pour l’instant.')} text={t('Celles que vous écrivez ici, ou sur un ordinateur relié, arrivent dans cette liste.')}>
      <button type="button" class="bt pri" onclick={write}><Ico name="notes" size={19} stroke={1.8} />{t('Écrire une note')}</button>
    </Empty>
  {:else}
    <Empty icon="notes" title={t('Aucune note ne correspond.')}><button type="button" class="bt" onclick={all}>{t('Toutes les notes')}</button></Empty>
  {/if}
{:else}
  {#if list.pinned.length}
    <h2 class="st up">{list.pinned.length > 1 ? t('Épinglées') : t('Épinglée')}</h2>
    <ul class="plain lst">{#each list.pinned as note (note.id)}<NoteLine {note} when={whenIn(note.updated_at)} />{/each}</ul>
  {/if}
  {#each groups as g (g.name)}
    <h2 class="st up">{g.name}</h2>
    <ul class="plain lst">{#each g.items as note (note.id)}<NoteLine {note} when={whenIn(note.updated_at)} />{/each}</ul>
  {/each}
  {#if list.more}<div use:nearEnd={() => list.next()} style="height: 1px"></div>{/if}
{/if}

<style>
  .bt { margin-top: 20px; }
  :global(.none p) + .bt { margin-top: 0; }
</style>
