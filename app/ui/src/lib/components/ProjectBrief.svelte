<script lang="ts">
  // Brief avant une réunion, sans IA : actions ouvertes (en retard d'abord, avec la vérification de
  // l'agent), décisions et questions laissées par la dernière réunion. Sans projet (#1722), celle de
  // la même série d'agenda, sinon avec les mêmes personnes.
  import { onMount } from 'svelte';
  import { actionChange, onActionUndone } from '../actionUndo';
  import { api, onEvent } from '../api';
  import type { Action, ProjectBrief } from '../types';
  import { href } from '../router.svelte';
  import { dayLabel, shortDate } from '../format';
  import { CHECK_LABEL, isOverdue, overdueFirst } from '../group';
  import { t, tn } from '../i18n.svelte';
  import ActionSuggestion from './ActionSuggestion.svelte';
  import Icon from './Icon.svelte';
  import Markdown from './Markdown.svelte';
  import { ownerName } from './speakers';

  let {
    projectId,
    meetingId,
    lists = true,
    onbrief,
  }: {
    /** None: the recall of the planned meeting `meetingId` (#1722). */
    projectId?: number | null;
    meetingId?: string;
    /** The open actions and last decisions. The project's overview shows its own (#1295). */
    lists?: boolean;
    onbrief?: (brief: ProjectBrief | null) => void;
  } = $props();


  let brief = $state<ProjectBrief | null>(null);
  /** The read in progress: an answer to an older one, or to a card since replaced, changes nothing. */
  let read = 0;
  async function load() {
    const my = ++read;
    let next: ProjectBrief | null = null;
    try {
      next = projectId ? await api.projectBrief(projectId, meetingId) : await api.meetingBrief({ meetingId: meetingId! });
    } catch {
      // Nothing to show.
    }
    if (my !== read) return;
    brief = next;
    onbrief?.(next);
  }
  onMount(() => {
    load();
    // A summary edited or written again says `steno://report` only.
    const offs = [onEvent('steno://meetings', load), onEvent('steno://report', load), onActionUndone(load)];
    return () => {
      read++;
      for (const off of offs) off();
    };
  });

  async function tickAction(a: Action) {
    const offerUndo = actionChange(a, true);
    await api.setActionStatus(a.id, 'done');
    offerUndo();
    await load();
  }

  const actions = $derived(
    overdueFirst(brief?.actions ?? []),
  );
  const overdue = $derived(actions.filter((a) => isOverdue(a)).length);
  const dueLabel = (due: string) => (/^\d{4}-\d{2}-\d{2}/.test(due) ? shortDate(due) : due);
  // Without the lists, the open actions are not something this card says.
  const empty = $derived(!!brief && !brief.last_meeting && !(lists && brief.actions.length));
</script>

<section class="brief" aria-label={t('Brief avant la réunion')}>
  {#if !brief}
    <p class="small faint">{t('Chargement…')}</p>
  {:else if empty}
    <p class="small faint">{lists ? t('Rien à préparer : pas encore de réunion passée ni d’action ouverte dans ce projet.') : t('Rien à reprendre d’une réunion passée.')}</p>
  {:else}
    {#if brief.last_meeting}
      <p class="small faint since">
        {brief.same_invitees ? t('Dernière réunion avec les mêmes invités :') : t('Depuis la dernière réunion :')}
        <a href={href(`/meetings/${brief.last_meeting.id}`)}>{brief.last_meeting.title ?? t('Réunion sans titre')}</a>
        · {dayLabel(brief.last_meeting.started_at)}
      </p>
    {/if}

    {#if lists}
      <h3 class="bh">
        {t('Actions ouvertes')}
        {#if overdue}<span class="late">{tn(overdue, '{n} en retard', '{n} en retard')}</span>{/if}
      </h3>
      {#if actions.length}
        <ul class="items">
          {#each actions as a (a.id)}
            <li class:late={isOverdue(a)}>
              <span class="grow">
                {#if a.owner}<b>{ownerName(a)}</b>{' — '}{/if}{a.text}
                <!-- Without a project, an action may come from an older meeting than the one above (#1722). -->
                {#if !projectId && a.meeting_id !== brief.last_meeting?.id}
                  <span class="source small faint">
                    {t('Vient de :')}
                    <a href={href(`/meetings/${a.meeting_id}`)}>{a.meeting_title ?? t('Réunion sans titre')}</a>
                    {#if a.meeting_started_at}· {dayLabel(a.meeting_started_at)}{/if}
                  </span>
                {/if}
              </span>
              {#if a.check && !a.said_done}<span class="chk {a.check.status}" title={a.check.evidence}>{t(CHECK_LABEL[a.check.status])}</span>{/if}
              {#if a.due}<span class="due">{#if isOverdue(a)}<Icon name="warn" size={11} /><span class="sr-only">{t('En retard :')}</span>{/if}{dueLabel(a.due)}</span>{/if}
              {#if a.said_done}<ActionSuggestion action={a} said={a.said_done} tick={() => tickAction(a)} reload={load} />{/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="small faint">{t('Aucune action en attente.')}</p>
      {/if}

      {#if brief.decisions.length}
        <h3 class="bh">{t('Décidé la dernière fois')}</h3>
        <ul class="items">
          {#each brief.decisions as d (d.id)}
            <li><Icon name="check" size={12} /><span class="grow">{d.text}</span></li>
          {/each}
        </ul>
      {/if}
    {/if}

    {#if brief.questions.trim()}
      <h3 class="bh">{t('Questions restées ouvertes')}</h3>
      <Markdown source={brief.questions} compact />
    {/if}
  {/if}
</section>

<style>
  .brief { display: flex; flex-direction: column; gap: 6px; }
  .since a, .source a { color: var(--text-2); }
  .source { display: block; }
  .bh { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 600; margin-top: 8px; }
  .late { color: var(--danger, var(--warn)); }
  .bh .late { font-size: var(--fs-micro); font-weight: 600; padding: 1px 7px; border-radius: var(--r-pill); background: var(--warn-soft); }
  .items { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .items li { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; font-size: var(--fs-body); line-height: 1.45; }
  .items li :global(.icon) { color: var(--ok); flex: none; }
  .items li > .grow { flex: 1 1 0; min-width: 0; }
  .chk { font-size: var(--fs-micro); font-weight: 600; color: var(--text-2); padding: 1px 7px; border-radius: var(--r-pill); background: var(--surface-2); flex: none; }
  .chk.done { background: var(--accent-soft); color: var(--accent-text); }
  .due { font-size: var(--fs-meta); color: var(--text-3); flex: none; }
  li.late .due { color: var(--warn); font-weight: 600; }
  li.late .due :global(.icon) { color: var(--warn); margin-right: 3px; }
</style>
