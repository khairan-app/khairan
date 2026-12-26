<script lang="ts">
  // « Réunions »: those to come, then the days already held.
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { pickable, projects } from '../../lib/projects.svelte';
  import { meetingTags } from '../../lib/tags';
  import type { MeetingFilter, TagCount, Upcoming } from '../../lib/types';
  import { onActions } from '../actionChanges';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import MeetingLine from '../components/MeetingLine.svelte';
  import PlanLine from '../components/PlanLine.svelte';
  import { dayName, grouped } from '../days';
  import { MeetingList } from '../meetingList.svelte';
  import { nav, push } from '../nav.svelte';
  import { calendarRead } from '../phoneCalendar.svelte';
  import { nearEnd } from '../seen';
  import { sheets } from '../sheets.svelte';

  const SOON = 3;
  const list = new MeetingList();
  let tag = $state('');
  let tags = $state.raw<TagCount[]>([]);
  let upcoming = $state.raw<Upcoming | null>(null);
  let allSoon = $state(false);
  let binned = $state(0);

  const everything = $derived(nav.meetingsProject === null && !tag);
  const groups = $derived(grouped(list.meetings, (m) => dayName(m.started_at)));
  const soon = $derived(
    [
      ...(upcoming?.planned ?? []).map((m) => ({ key: m.id, at: m.started_at, meeting: m, event: undefined })),
      ...(upcoming?.events ?? []).filter((e) => !e.meeting_id && !e.all_day).map((e) => ({ key: `e ${e.id}`, at: e.start, meeting: undefined, event: e })),
    ].sort((a, b) => Date.parse(a.at) - Date.parse(b.at)),
  );

  $effect(() => {
    const f: MeetingFilter = {};
    if (nav.meetingsProject !== null) f.projectId = nav.meetingsProject;
    if (tag) f.tag = tag;
    untrack(() => void list.load(f));
  });
  const readSoon = () => void api.upcoming(7).then((u) => (upcoming = u), () => {});
  function around() {
    readSoon();
    void api.listTags().then((l) => (tags = meetingTags(l)), () => {});
    void api.listTrashedMeetings({ limit: 1 }).then((p) => (binned = p.total), () => {});
  }
  $effect(() => {
    if (calendarRead.at) untrack(readSoon);
  });
  onMount(() => {
    around();
    let later: ReturnType<typeof setTimeout> | undefined;
    const again = () => {
      clearTimeout(later);
      later = setTimeout(() => {
        void list.load();
        around();
      }, 250);
    };
    const offs = [onEvent('steno://meetings', again), onEvent('steno://report', again), onActions(again)];
    return () => {
      for (const off of offs) off();
      clearTimeout(later);
      list.stop();
    };
  });
  function all() {
    nav.meetingsProject = null;
    tag = '';
  }
  function only(project: number | null, label = '') {
    const on = project !== null ? nav.meetingsProject === project : tag === label;
    all();
    if (on) return;
    nav.meetingsProject = project;
    tag = label;
  }
</script>

<div class="pg-top"><h1 class="t1">{t('Réunions')}</h1></div>
<button type="button" class="srch tap" onclick={() => push({ kind: 'search', of: 'meeting' })}><Ico name="search" size={19} stroke={1.9} />{t('Rechercher dans les réunions')}</button>

{#if !everything || list.meetings.length || soon.length}
  <div class="cps" role="group" aria-label={t('Filtrer les réunions')}>
    <button type="button" class="cp f tap" class:on={everything} aria-pressed={everything} onclick={all}>{t('Toutes')}</button>
    {#each pickable(projects.list, nav.meetingsProject) as p (p.id)}
      <button type="button" class="cp f tap" class:on={nav.meetingsProject === p.id} aria-pressed={nav.meetingsProject === p.id} onclick={() => only(p.id)}><Ico name="project" size={15} stroke={1.8} /><span>{p.name}</span></button>
    {/each}
    {#each tags as x (x.tag)}
      <button type="button" class="cp f tap" class:on={tag === x.tag} aria-pressed={tag === x.tag} onclick={() => only(null, x.tag)}><Ico name="tag" size={15} stroke={1.8} /><span>{x.tag}</span></button>
    {/each}
  </div>
{/if}

{#if everything && soon.length}
  <h2 class="st up">{t('À venir')}</h2>
  <div class="day coming">{#each allSoon ? soon : soon.slice(0, SOON) as s (s.key)}<PlanLine meeting={s.meeting} event={s.event} />{/each}</div>
  {#if soon.length > SOON && !allSoon}<button type="button" class="bt gh wide more" onclick={() => (allSoon = true)}>{t('Voir les autres')}</button>{/if}
{/if}

{#if !list.loaded}
  <Late />
{:else if !list.meetings.length}
  {#if !everything}
    <Empty icon="meetings" title={t('Aucune réunion ne correspond.')}><button type="button" class="bt" onclick={all}>{t('Toutes les réunions')}</button></Empty>
  {:else if !soon.length}
    <Empty icon="meetings" title={t('Aucune réunion pour l’instant.')} text={t('Celles que vous enregistrez ici, ou sur un ordinateur relié, arrivent dans cette liste.')}>
      <button type="button" class="bt pri" onclick={() => (sheets.record = {})}><Ico name="mic" size={19} stroke={1.8} />{t('Enregistrer une réunion')}</button>
    </Empty>
  {/if}
{:else}
  {#each groups as g (g.name)}
    <h2 class="st up">{g.name}</h2>
    <ul class="plain lst">{#each g.items as meeting (meeting.id)}<MeetingLine {meeting} />{/each}</ul>
  {/each}
  {#if list.more}<div use:nearEnd={() => list.next()} style="height: 1px"></div>{/if}
{/if}
{#if binned}
  <button type="button" class="bt gh wide bin" onclick={() => push({ kind: 'trash', of: 'meetings' })}><Ico name="trash" size={18} stroke={1.8} />{t('Corbeille')}</button>
{/if}

<style>
  .more, .bin { color: var(--accent-text) !important; }
  .bin { margin-top: 22px !important; }
</style>
