<script lang="ts">
  // « Points prévus » (#1098): the check boxes prepared before the meeting, whether each was covered,
  // and « Reporter » towards a coming meeting. Drawn here only: never part of the summary's text.
  // `planned`: a meeting never listened to, where only « Reporter » and what was carried over show.
  import { api } from '../../lib/api';
  import type { MeetingDetail, PointState, Upcoming } from '../../lib/types';
  import { offset, time, upcomingDay } from '../../lib/format';
  import { canCarry, carriedLabel, plannedPoints, pointState, stateLabel, type PlannedPoint } from '../../lib/points';
  import { isReadOnly } from '../../lib/readOnly';
  import { plainLine } from '../../lib/plainLine';
  import { openTranscript } from '../../lib/openTranscript.svelte';
  import { navigate } from '../../lib/router.svelte';
  import { toast, toastError } from '../../lib/ui.svelte';
  import { t, tn } from '../../lib/i18n.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';

  let { detail }: { detail: MeetingDetail } = $props();
  const m = $derived(detail.meeting);
  const planned = $derived(m.status === 'planned');
  const readOnly = isReadOnly();
  const points = $derived(m.status === 'live' ? [] : plannedPoints(detail.notes, m));
  const stored = $derived(new Map((detail.point_states ?? []).map((s) => [s.note_id, s])));
  const carriable = $derived(!readOnly && points.some((p) => canCarry(p, stored.get(p.noteId))));
  const carriedOver = $derived(points.filter((p) => stored.get(p.noteId)?.carried));
  const STATES: PointState[] = ['covered', 'not_covered', 'unverified'];
  /** How far ahead the calendar is read, and the most meetings the menu offers. */
  const DAYS = 14;
  const MOST = 8;

  let upcoming = $state<Upcoming | null>(null);
  $effect(() => {
    void detail;
    if (!carriable) return;
    api.upcoming(DAYS).then((u) => (upcoming = u), toastError);
  });

  type Target = { key: string; title: string; at: string; rank: number; confidential: boolean; id: () => Promise<string> };

  // The next ones: those with the same title first, then the same project's, then the others.
  const targets = $derived.by((): Target[] => {
    if (!upcoming) return [];
    const rank = (title: string | null, project: number | null | undefined) =>
      title && title === m.title ? 0 : project != null && project === m.project_id ? 1 : 2;
    const meetings: Target[] = upcoming.planned
      .filter((x) => x.id !== m.id)
      .map((x) => ({ key: `m:${x.id}`, title: x.title ?? t('Réunion sans titre'), at: x.started_at, rank: rank(x.title, x.project_id), confidential: x.confidential, id: async () => x.id }));
    // A calendar meeting not prepared yet: created as « Préparer » creates it.
    const events: Target[] = upcoming.events
      .filter((e) => !e.all_day && e.meeting_id === null && Date.parse(e.end) > Date.now())
      .map((e) => ({ key: `e:${e.id}`, title: e.title || t('Sans titre'), at: e.start, rank: rank(e.title, null), confidential: false, id: async () => (await api.planMeeting(e.title, e.start, e.id)).id }));
    return [...meetings, ...events].sort((a, b) => a.rank - b.rank || Date.parse(a.at) - Date.parse(b.at)).slice(0, MOST);
  });

  const items = $derived.by((): MenuItem[] => {
    if (!targets.length) return [{ stacked: true, label: t('Aucune réunion à venir'), hint: t('Prévoyez-en une dans Réunions.'), disabled: true, action: () => {} }];
    return targets.map((x) => {
      const refused = m.confidential && !x.confidential;
      return {
        key: x.key,
        stacked: true,
        label: `${x.title} · ${upcomingDay(x.at)} ${time(x.at)}`,
        hint: refused ? t('Pas confidentielle : impossible depuis une réunion confidentielle') : undefined,
        disabled: refused,
        action: () => carry(x),
      };
    });
  });

  async function carry(target: Target) {
    try {
      const carried = await api.carryPoints(m.id, await target.id());
      if (!carried.length) return;
      toast(tn(carried.length, '{n} point reporté sur « {title} »', '{n} points reportés sur « {title} »', { title: target.title }), 'info', {
        action: { label: t('Annuler'), run: () => void api.undoCarryPoints(carried).catch(toastError) },
      });
    } catch (e) {
      toastError(e);
    }
  }

  // As a line of note shown outside the editor: a link's label, no marks.
  const shown = (text: string) => plainLine(text) || text;

  async function setState(p: PlannedPoint, list: HTMLSelectElement) {
    try {
      await api.setPointState(p.noteId, list.value as PointState);
    } catch (e) {
      // Nothing was kept: the list says again what is.
      list.value = pointState(p, stored.get(p.noteId));
      toastError(e);
    }
  }
</script>

{#snippet reporter()}
  <!-- Once the coming meetings are read: the list is placed at the size it opens at. -->
  {#if carriable && upcoming}
    <span class="reporter"><Menu label={t('Reporter')} icon="calendar" {items} long /></span>
  {/if}
{/snippet}

{#snippet carried(noteId: number)}
  {@const c = stored.get(noteId)?.carried}
  {#if c?.started_at}
    <button type="button" class="link" onclick={() => navigate(`/meetings/${c.meeting_id}`)}>{carriedLabel(c)}</button>
  {:else if c}
    <span class="faint">{carriedLabel(c)}</span>
  {/if}
{/snippet}

{#if planned && (carriable || carriedOver.length)}
  <div class="later">
    {@render reporter()}
    {#if carriedOver.length}
      <ul>
        {#each carriedOver as p (p.noteId)}<li><span>{shown(p.text)}</span> {@render carried(p.noteId)}</li>{/each}
      </ul>
    {/if}
  </div>
{:else if !planned && points.length}
  <section class="card points" aria-labelledby="points-title">
    <div class="head">
      <h3 id="points-title"><Icon name="check" size={14} />{t('Points prévus')}</h3>
      {@render reporter()}
    </div>
    <ul>
      {#each points as p (p.noteId)}
        {@const s = stored.get(p.noteId)}
        {@const state = pointState(p, s)}
        <li>
          <span class="text">{shown(p.text)}</span>
          <span class="state">
            <select class="input" value={state} disabled={readOnly} aria-label={t('État du point « {point} »', { point: shown(p.text) })} onchange={(e) => void setState(p, e.currentTarget)}>
              {#each STATES as v (v)}<option value={v}>{stateLabel(v)}</option>{/each}
            </select>
            {#if state === 'covered' && s?.segment_id != null}
              <button type="button" class="link tnum" aria-label={t('Voir la transcription à {time}', { time: offset(s.at_s) })} onclick={(e) => openTranscript({ segment: String(s.segment_id) }, e.currentTarget)}>· {offset(s.at_s)}</button>
            {/if}
            {@render carried(p.noteId)}
          </span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .points { padding: 12px 16px; margin: 12px 0 4px; max-width: 72ch; font-size: var(--fs-body); }
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .head h3 { display: flex; align-items: center; gap: 6px; margin: 0; font-size: var(--fs-h3); white-space: nowrap; }
  ul { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  li { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; }
  .text { flex: 1 1 16ch; min-width: 0; overflow-wrap: anywhere; }
  .state { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  select { width: auto; min-height: 28px; }
  .link { border: 0; background: none; padding: 0 4px; min-width: 24px; min-height: 24px; font: inherit; color: var(--accent-text); cursor: pointer; border-radius: 4px; text-align: left; }
  .link:hover { text-decoration: underline; }
  .later { margin-top: 10px; display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  .later li { justify-content: flex-start; }
  /* Its names wrap: narrow enough for the column at the smallest window. */
  .reporter :global(.menu .pop) { max-width: 256px; }
  /* The list opens downwards: its chevron says so. */
  .reporter :global(button[aria-haspopup] > svg:last-of-type) { transform: rotate(90deg); }
</style>
