<script lang="ts">
  // « Notes »: the pinned ones, then the most recent first, in the place chosen (a project, a folder, a tag).
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { addDays, shortDayName, useToday } from '../../lib/dayNote.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { folderPath } from '../../lib/memoFolders';
  import { memoFolders, notesPlace, useFolders } from '../../lib/memoFolders.svelte';
  import { memoTags } from '../../lib/tags';
  import Empty from '../components/Empty.svelte';
  import FilterChips from '../components/FilterChips.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NoteLine from '../components/NoteLine.svelte';
  import { grouped, period, whenAlone, whenIn } from '../days';
  import { push } from '../nav.svelte';
  import { writeNote } from '../noteActions';
  import { DayList, NoteList, placeFilter } from '../noteList.svelte';
  import { place } from '../place.svelte';
  import { tn } from '../numbers';
  import { nearEnd } from '../seen';
  import { sheets } from '../sheets.svelte';
  import { speech } from '../speech.svelte';
  import { watch } from '../watch.svelte';

  const list = new NoteList();
  // The notes of the day, gathered behind one line: how many, and the last (#1178).
  const days = new DayList(1);
  const today = useToday();
  const lastDay = $derived.by(() => {
    const day = days.notes[0]?.day;
    if (!day) return '';
    if (day === today.day) return t('dernière aujourd’hui');
    if (day === addDays(today.day, -1)) return t('dernière hier');
    return t('dernière le {date}', { date: shortDayName(day, today.day) });
  });
  const none = $derived(!list.notes.length && !list.pinned.length && !days.total);
  const everything = $derived(notesPlace.project === 'all' && notesPlace.folder === null && !place.tag);
  const folder = $derived(notesPlace.folder === null ? '' : folderPath(memoFolders.tree.folders, notesPlace.folder).join(' › '));
  const groups = $derived(grouped(list.notes, (m) => period(m.updated_at)));

  $effect(() => {
    const f = placeFilter();
    untrack(() => {
      void list.load({ ...f, groupDayNotes: true });
      void days.load(f);
    });
  });

  const readTags = () => void api.listTags().then((l) => (place.tags = memoTags(l)), () => {});
  onMount(() => {
    readTags();
    let soon: ReturnType<typeof setTimeout> | undefined;
    const offs = [
      useFolders(),
      onEvent('steno://memos', (ev) => {
        list.changed(ev);
        days.changed(ev);
        if (ev.change === 'body') return;
        clearTimeout(soon);
        soon = setTimeout(readTags, 300);
      }),
    ];
    return () => {
      for (const off of offs) off();
      clearTimeout(soon);
      list.stop();
      days.stop();
    };
  });

  function all() {
    notesPlace.project = 'all';
    notesPlace.folder = null;
    place.tag = '';
  }
  /** Imported where the list is. */
  const bring = () => push({ kind: 'import', folder: notesPlace.folder, project: /^\d+$/.test(notesPlace.project) ? Number(notesPlace.project) : null });
  function inProject(project: string) {
    notesPlace.project = project || 'all';
    notesPlace.folder = null;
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

{#if !everything || !none}
  <FilterChips label={t('Filtrer les notes')} {everything} project={folder || notesPlace.project === 'all' ? '' : notesPlace.project} tag={place.tag} tags={place.tags} loose onall={all} onproject={inProject} ontag={(tag) => (place.tag = tag)}>
    {#if folder}<button type="button" class="cp f tap on" aria-pressed="true" onclick={all}><Ico name="folder" size={15} stroke={1.8} /><span>{folder}</span></button>{/if}
  </FilterChips>
{/if}

{#if watch.now?.notes}
  <div class="inf"><Ico name="watch" size={19} /><p>{tn(watch.now.notes, 'Une note dite à votre montre arrive.', '{n} notes dites à votre montre arrivent.')} {speech.missing ? t('Il manque le modèle qui écrit leur texte.') : t('Le texte est écrit sur ce téléphone.')}</p></div>
{/if}
{#if !list.loaded || !days.loaded}
  <Late />
{:else if none}
  {#if everything}
    <Empty icon="notes" title={t('Aucune note pour l’instant.')} text={t('Celles que vous écrivez ici, ou sur un ordinateur relié, arrivent dans cette liste.')}>
      <button type="button" class="bt pri" onclick={write}><Ico name="notes" size={19} stroke={1.8} />{t('Écrire une note')}</button>
      <button type="button" class="bt second" onclick={bring}>{t('Importer des notes…')}</button>
    </Empty>
  {:else}
    <Empty icon="notes" title={t('Aucune note ne correspond.')}>
      <button type="button" class="bt" onclick={all}>{t('Toutes les notes')}</button>
      {#if !place.tag}<button type="button" class="bt second" onclick={bring}>{t('Importer des notes…')}</button>{/if}
    </Empty>
  {/if}
{:else}
  {#if list.pinned.length}
    <h2 class="st up">{list.pinned.length > 1 ? t('Épinglées') : t('Épinglée')}</h2>
    <ul class="plain lst">{#each list.pinned as note (note.id)}<NoteLine {note} when={whenAlone(note.updated_at)} />{/each}</ul>
  {/if}
  {#if days.total}
    <div class="cd days" data-day-group>
      <button type="button" class="rw" onclick={() => push({ kind: 'days' })}>
        <i><Ico name="calendar" size={19} stroke={1.8} /></i>
        <span><b>{t('Notes du jour')}</b><small>{tn(days.total, '{n} note', '{n} notes')} · {lastDay}</small></span>
        <span class="v"><Ico name="chevron" size={16} stroke={2} /></span>
      </button>
    </div>
  {/if}
  {#each groups as g (g.name)}
    <h2 class="st up">{g.name}</h2>
    <ul class="plain lst">{#each g.items as note (note.id)}<NoteLine {note} when={whenIn(note.updated_at)} />{/each}</ul>
  {/each}
  {#if list.more}<div use:nearEnd={() => list.next()} style="height: 1px"></div>{/if}
{/if}

<style>
  .days { margin-top: 13px; }
  .bt { margin-top: 20px; }
  .bt.second { margin-top: 11px; }
  :global(.none p) + .bt { margin-top: 0; }
</style>
