<script lang="ts">
  // The project's meetings. Each one with a summary unfolds it in place; one switch unfolds them
  // all, to read them one after the other (the former « Comptes rendus » tab).
  import { href } from '../../lib/router.svelte';
  import type { MeetingSummary, ProjectDetail, ProjectReport } from '../../lib/types';
  import { dayLabel, duration, time, upcomingDay } from '../../lib/format';
  import { t, tn } from '../../lib/i18n.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Markdown from '../../lib/components/Markdown.svelte';

  let {
    project,
    meetings,
    planned,
    groups,
    more,
    loadingMore,
    loadOlder,
    detach,
    someUnassigned,
    onattach,
    reports,
    showAll,
    onshowall,
  }: {
    project: ProjectDetail;
    meetings: MeetingSummary[];
    planned: MeetingSummary[];
    groups: { day: string; items: MeetingSummary[] }[];
    more: boolean;
    loadingMore: boolean;
    loadOlder: () => void;
    detach: (m: MeetingSummary) => void;
    someUnassigned: boolean;
    onattach: () => void;
    reports: ProjectReport[];
    showAll: boolean;
    onshowall: (on: boolean) => void;
  } = $props();

  const summaries = $derived(new Map(reports.map((r) => [r.meeting_id, r])));
  /** Meetings unfolded (or folded) by hand, against what the switch says. */
  let toggled = $state<string[]>([]);
  const unfolded = (mid: string) => toggled.includes(mid) !== showAll;
  const toggle = (mid: string) => (toggled = toggled.includes(mid) ? toggled.filter((x) => x !== mid) : [...toggled, mid]);
  function setAll(on: boolean) {
    toggled = [];
    onshowall(on);
  }
</script>

{#if (!project.archived && someUnassigned) || reports.length}
  <div class="row attach">
    {#if reports.length}
      <label class="allsum small"><input type="checkbox" class="switch" checked={showAll} onchange={(e) => setAll(e.currentTarget.checked)} />{t('Afficher les comptes rendus')} <span class="cnt">{reports.length}</span></label>
    {/if}
    <span class="grow"></span>
    {#if !project.archived && someUnassigned}
      <button class="btn sm" onclick={onattach} aria-haspopup="dialog"><Icon name="plus" size={13} />{t('Rattacher des réunions…')}</button>
    {/if}
  </div>
{/if}
{#if showAll && !reports.length}
  <p class="small faint">{t('Aucun compte rendu pour l’instant.')}</p>
{/if}
{#if planned.length}
  <h2 class="label day">{t('À venir')}</h2>
  {#each planned as m (m.id)}
    <div class="mrow">
      <a class="grow mlink" href={href(`/meetings/${m.id}`)}><span class="title ellipsis">{m.title ?? t('Réunion sans titre')}</span></a>
      <span class="when">{upcomingDay(m.started_at)} · {time(m.started_at)}</span>
    </div>
  {/each}
{/if}
{#each groups as g (g.day)}
  <h2 class="label day">{g.day}</h2>
  {#each g.items as m (m.id)}
    {@const summary = summaries.get(m.id)}
    {@const title = m.title ?? t('Réunion sans titre')}
    <div class="mrow">
      <a class="grow mlink" href={href(`/meetings/${m.id}`)}>
        <span class="title ellipsis">{title}</span>
        <span class="sub">
          {time(m.started_at)} · {duration(m.started_at, m.ended_at)}
          {#if m.open_actions}<span class="sep">·</span>{tn(m.open_actions, '{n} action', '{n} actions')}{/if}
          {#if m.confidential}<span class="sep">·</span>{t('Confidentielle')}{/if}
        </span>
      </a>
      {#if summary}
        <button class="btn ghost sm unfold" onclick={() => toggle(m.id)} aria-expanded={unfolded(m.id)} aria-label={t('Compte rendu de « {title} »', { title })}>
          <Icon name="chevron" size={12} stroke={2} />{t('Compte rendu')}
        </button>
      {/if}
      <button class="btn ghost sm icon" onclick={() => detach(m)} title={t('Retirer du projet')} aria-label={t('Retirer « {title} » du projet', { title: m.title ?? t('Sans titre') })}><Icon name="x" size={13} /></button>
    </div>
    {#if summary && unfolded(m.id)}
      <article class="rcard" aria-label={t('Compte rendu de « {title} »', { title })}>
        <p class="when rhead">{dayLabel(summary.started_at)}{#if summary.version > 1}{' · '}v{summary.version}{/if}</p>
        <Markdown source={summary.markdown} compact />
      </article>
    {/if}
  {/each}
{/each}
{#if more}
  <button class="btn ghost sm older" onclick={() => loadOlder()} disabled={loadingMore}>{t('Afficher les réunions plus anciennes')}</button>
{/if}
{#if !meetings.length}
  <div class="empty"><Icon name="meetings" size={24} stroke={1.5} /><p>{t('Aucune réunion dans ce projet.')}</p></div>
{/if}

<style>
  .attach { flex-wrap: wrap; gap: 8px; }
  .allsum { display: inline-flex; align-items: center; gap: 8px; cursor: pointer; }
  .unfold { flex: none; color: var(--text-2); }
  .unfold :global(.icon) { transition: transform var(--t) var(--ease); }
  .unfold[aria-expanded='true'] :global(.icon) { transform: rotate(90deg); }
  .rhead { margin-bottom: 6px; }
  .day { padding: 14px 0 6px; }
  .attach { margin-bottom: 8px; }
  .older { display: flex; margin: 10px auto 0; }
  .mrow { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 10px; }
  .mrow:hover { background: var(--hover); }
  .mlink { display: flex; flex-direction: column; min-width: 0; text-decoration: none; color: inherit; }
  .title { font-weight: 600; font-size: 13.5px; }
  .sub { color: var(--text-3); font-size: var(--fs-meta); margin-top: 2px; display: flex; align-items: center; flex-wrap: wrap; }
  .sep { margin: 0 6px; }
  .when { font-size: var(--fs-meta); color: var(--text-3); white-space: nowrap; }
  .rcard { padding: 16px 18px; margin-bottom: 14px; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
</style>
