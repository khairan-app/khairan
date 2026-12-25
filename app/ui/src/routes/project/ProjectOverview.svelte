<script lang="ts">
  // Where the project stands, on one screen (#1295): its status, the open actions, the next meeting
  // and the latest decisions, from what the page already loads. A project with no meeting offers
  // its first steps (#1322).
  import type { Snippet } from 'svelte';
  import { href } from '../../lib/router.svelte';
  import type { Action, ActionCheck, Decision, MeetingSummary, ProjectDetail, Request } from '../../lib/types';
  import { isoDate, relDay, shortDate, time, upcomingDay } from '../../lib/format';
  import { isOverdue, overdueFirst } from '../../lib/group';
  import { t, tk, tn } from '../../lib/i18n.svelte';
  import { ownerName } from '../../lib/components/speakers';
  import AgentGate from '../../lib/components/AgentGate.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Markdown from '../../lib/components/Markdown.svelte';
  import ProjectBrief from '../../lib/components/ProjectBrief.svelte';
  import RequestCard from '../../lib/components/RequestCard.svelte';
  import JobNote from './JobNote.svelte';

  let {
    id,
    project,
    meetings,
    planned,
    actions,
    decisions,
    hasReports,
    notesTotal,
    listening,
    someUnassigned,
    noContext,
    refreshing,
    refreshStatus,
    question = $bindable(),
    answer = $bindable(),
    sending,
    ask,
    proposal,
    onstart,
    onattach,
    onprepare,
  }: {
    id: number;
    project: ProjectDetail;
    meetings: MeetingSummary[];
    /** Planned meetings, the soonest first. */
    planned: MeetingSummary[];
    actions: Action[];
    decisions: Decision[];
    hasReports: boolean;
    notesTotal: number;
    listening: boolean;
    someUnassigned: boolean;
    noContext: boolean;
    refreshing: boolean;
    refreshStatus: () => void;
    question: string;
    answer: Request | null;
    sending: boolean;
    ask: () => void;
    proposal: Snippet;
    onstart: () => void;
    onattach: () => void;
    onprepare: () => void;
  } = $props();

  const STATUS_FAILED = tk('Échec de la dernière mise à jour : {error}');
  const CHECK_LABEL: Record<ActionCheck['status'], string> = {
    done: tk('Semble faite'),
    in_progress: tk('En cours'),
    not_started: tk('Pas commencée'),
    unknown: tk('Rien trouvé'),
  };

  const openActions = $derived(overdueFirst(actions.filter((a) => a.status === 'open')));
  const late = $derived(openActions.filter((a) => isOverdue(a)).length);
  const dueLabel = (due: string) => (/^\d{4}-\d{2}-\d{2}/.test(due) ? shortDate(due) : due);
  // The core lists them by meeting, the latest first.
  const standing = $derived(decisions.filter((d) => !d.replaced_in));
  // A meeting planned on an earlier day and never held is not the next one.
  const next = $derived(planned.find((m) => isoDate(new Date(m.started_at)) >= isoDate(new Date())));
  const fresh = $derived(!meetings.length);

  // A long status is folded so that the actions and the next meeting stay on the first screen.
  let statusText: HTMLElement | undefined = $state();
  let unfolded = $state(false);
  let overflows = $state(false);
  $effect(() => {
    const el = statusText;
    void project.status?.markdown;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const measure = () => {
      if (!unfolded) overflows = el.scrollHeight > el.clientHeight + 1;
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    return () => observer.disconnect();
  });
</script>

{#if fresh}
  <div class="empty" data-project-start>
    <Icon name="meetings" size={24} stroke={1.5} />
    <p>{t('Aucune réunion dans ce projet.')}</p>
    <!-- The next steps (#1322), each one an action found elsewhere: none on an archived project. -->
    {#if !project.archived}
      <div class="row steps">
        <button class="btn sm primary" onclick={onstart} disabled={listening} title={listening ? t('Une réunion est déjà en cours') : t('Démarrer l’écoute dans ce projet')}>
          <Icon name="play" size={12} stroke={2} />{t('Démarrer l’écoute')}
        </button>
        {#if someUnassigned}
          <button class="btn sm" onclick={onattach} aria-haspopup="dialog"><Icon name="plus" size={13} />{t('Rattacher des réunions…')}</button>
        {/if}
        {#if !notesTotal}
          <a class="btn sm" href={href(`/notes/new?project=${id}`)}><Icon name="notes" size={14} />{t('Nouvelle note')}</a>
        {/if}
      </div>
      {#if noContext}
        <button class="btn sm ghost" onclick={onprepare}><Icon name="pencil" size={13} />{t('Préparer le contexte de base')}</button>
        <p class="small faint">{t('Cinq questions, facultatives : les comptes rendus du projet s’en servent.')}</p>
      {/if}
    {/if}
  </div>
  <!-- Under the first steps: a new project reads them first. -->
  {@render asking()}
{/if}

<!-- On a project with meetings, the question comes after the status: the page first says where the
     project stands. -->
{#if project.status || !fresh || hasReports}
  <section class="block" aria-labelledby="pover-status">
    <div class="row shead">
      <h2 class="sec" id="pover-status">{t('État du projet')}</h2>
      {#if project.status}
        <span class="small faint grow">{t('Mis à jour {when}', { when: relDay(project.status.updated_at).toLowerCase() })}{#if project.status.stale}{' · '}<span class="pill-stale">{t('Nouveau compte rendu depuis')}</span>{/if}</span>
        {#if !project.confidential}
          <AgentGate align="end">
            {#snippet children(off)}
              <button class="btn sm" onclick={refreshStatus} disabled={off || refreshing}><Icon name="refresh" size={13} />{refreshing ? t('Mise à jour…') : t('Mettre à jour')}</button>
            {/snippet}
          </AgentGate>
        {/if}
      {/if}
    </div>
    {#if project.status}
      <JobNote job={project.status_job} failed={STATUS_FAILED} />
      <article class="rcard" aria-label={t('État du projet')}>
        <div class="stext" class:folded={!unfolded} class:cut={overflows && !unfolded} bind:this={statusText} onfocusin={() => (unfolded = true)}>
          <Markdown source={project.status.markdown} compact />
        </div>
        {#if overflows}
          <button class="btn ghost sm" aria-expanded={unfolded} onclick={() => (unfolded = !unfolded)}>{unfolded ? t('Réduire') : t('Lire tout l’état')}</button>
        {/if}
      </article>
      <p class="small faint">{t('Rédigé par l’agent à partir des comptes rendus, actions et décisions du projet ; mis à jour après chaque nouveau compte rendu.')}</p>
    {:else}
      <div class="invite">
        <p>{t('Pas encore d’état du projet.')}</p>
        <p class="small faint">{t('L’agent résume où en est le projet à partir de ses comptes rendus, actions et décisions, puis le tient à jour après chaque nouveau compte rendu. Il peut aussi proposer de compléter le contexte de base.')}</p>
        {#if project.confidential}
          <p class="small faint">{t('Projet confidentiel : aucun appel à une IA qui quitte l’ordinateur.')}</p>
        {:else if hasReports}
          <AgentGate align="start">
            {#snippet children(off)}
              <button class="btn sm primary" onclick={refreshStatus} disabled={off || refreshing}><Icon name="agent" size={13} />{refreshing ? t('Rédaction…') : t('Rédiger l’état du projet')}</button>
            {/snippet}
          </AgentGate>
          <JobNote job={project.status_job} failed={STATUS_FAILED} />
        {:else}
          <p class="small faint">{t('Il faut au moins un compte rendu dans le projet.')}</p>
        {/if}
      </div>
    {/if}
  </section>
{/if}

{#if !fresh}
  {@render asking()}
{/if}

{#if !fresh || openActions.length}
  <section class="block" aria-labelledby="pover-actions">
    <div class="row shead">
      <h2 class="sec" id="pover-actions">{t('Actions en attente')}</h2>
      {#if late}<span class="nlate">{tn(late, '{n} en retard', '{n} en retard')}</span>{/if}
      <span class="grow"></span>
      {#if openActions.length}<a class="small all" href={href(`/projects/${id}?tab=actions`)}>{tn(openActions.length, 'Voir l’action', 'Voir les {n} actions')}</a>{/if}
    </div>
    {#if openActions.length}
      <ul class="items">
        {#each openActions.slice(0, 5) as a (a.id)}
          <li class:late={isOverdue(a)}>
            <span class="grow">{#if a.owner}<b>{ownerName(a)}</b>{' — '}{/if}{a.text}</span>
            {#if a.check}<span class="chk {a.check.status}" title={a.check.evidence}>{t(CHECK_LABEL[a.check.status])}</span>{/if}
            {#if a.due}<span class="due">{#if isOverdue(a)}<Icon name="warn" size={11} /><span class="sr-only">{t('En retard :')}</span>{/if}{dueLabel(a.due)}</span>{/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="small faint">{t('Aucune action en attente.')}</p>
    {/if}
  </section>
{/if}

{#if !fresh || next}
  <section class="block rcard">
    <h2 class="sec bhead"><Icon name="calendar" size={14} />{t('Avant la prochaine réunion')}</h2>
    {#if next}
      <p class="next"><a href={href(`/meetings/${next.id}`)}>{next.title ?? t('Réunion sans titre')}</a> <span class="small faint">{upcomingDay(next.started_at)} · {time(next.started_at)}</span></p>
    {:else}
      <p class="small faint">{t('Aucune réunion prévue dans ce projet.')}</p>
    {/if}
    <ProjectBrief projectId={id} lists={false} />
  </section>
{/if}

<!-- After what the first screen must show: the proposed context can be long. -->
{@render proposal()}

{#if standing.length}
  <section class="block" aria-labelledby="pover-decisions">
    <div class="row shead">
      <h2 class="sec" id="pover-decisions">{t('Dernières décisions')}</h2>
      <span class="grow"></span>
      <a class="small all" href={href(`/projects/${id}?tab=decisions`)}>{t('Voir toutes les décisions')}</a>
    </div>
    <ul class="items">
      {#each standing.slice(0, 3) as d (d.id)}
        <li><Icon name="check" size={12} /><span class="grow">{d.text}</span></li>
      {/each}
    </ul>
  </section>
{/if}

{#snippet asking()}
  {#if !project.confidential}
    <form class="row ask" onsubmit={(e) => { e.preventDefault(); ask(); }}>
      <AgentGate block align="start">
        {#snippet children(off)}
          <input class="input grow" bind:value={question} disabled={off} placeholder={t('Ex. Qu’a-t-on décidé pour l’export ?')} aria-label={t('Question sur ce projet')} />
          <button class="btn" type="submit" disabled={off || !question.trim() || sending}><Icon name="ask" size={14} />{t('Demander à l’IA')}</button>
        {/snippet}
      </AgentGate>
    </form>
    {#if answer}
      <section class="answer" aria-label={t('Réponse sur le projet')}>
        <div class="row"><span class="label grow">{t('Réponse de l’IA, d’après les réunions du projet')}</span><button class="btn ghost sm icon" onclick={() => (answer = null)} aria-label={t('Fermer la réponse')}><Icon name="x" size={13} /></button></div>
        <RequestCard req={answer} />
      </section>
    {/if}
  {/if}
{/snippet}

<style>
  /* A narrow panel: the button goes under the field, which stays readable. */
  .ask { gap: 8px; margin-bottom: 14px; flex-wrap: wrap; }
  .ask :global(.gate) { flex-wrap: wrap; gap: 8px; }
  .ask input { flex: 1 1 220px; min-width: min(220px, 100%); }
  .answer { margin-bottom: 14px; display: flex; flex-direction: column; gap: 6px; }
  .steps { flex-wrap: wrap; justify-content: center; gap: 8px; }
  .block { margin-bottom: 14px; }
  .shead { gap: 8px; align-items: center; flex-wrap: wrap; margin-bottom: 6px; }
  .shead h2 { margin: 0; }
  .stext.folded { max-height: 132px; overflow: hidden; }
  .stext.cut { mask-image: linear-gradient(#000 70%, transparent); }
  article.rcard { margin-bottom: 8px; padding-block: 10px; }
  .invite { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  .pill-stale { color: var(--accent-text); font-weight: 600; }
  .nlate { font-size: var(--fs-micro); font-weight: 600; padding: 1px 7px; border-radius: var(--r-pill); background: var(--warn-soft); color: var(--danger, var(--warn)); }
  .all { color: var(--text-2); }
  .items { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .items li { display: flex; align-items: baseline; gap: 8px; font-size: var(--fs-body); line-height: 1.45; }
  .items li :global(.icon) { color: var(--ok); flex: none; }
  .chk { font-size: var(--fs-micro); font-weight: 600; color: var(--text-2); padding: 1px 7px; border-radius: var(--r-pill); background: var(--surface-2); flex: none; }
  .chk.done { background: var(--accent-soft); color: var(--accent-text); }
  .due { font-size: var(--fs-meta); color: var(--text-3); flex: none; }
  li.late .due { color: var(--warn); font-weight: 600; }
  li.late .due :global(.icon) { color: var(--warn); margin-right: 3px; }
  .bhead { display: flex; align-items: center; gap: 8px; margin-bottom: 6px; }
  .next { margin-bottom: 4px; font-weight: 600; }
  .next span { font-weight: 400; margin-left: 6px; }
  .rcard { padding: 16px 18px; margin-bottom: 14px; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
  .sec { font-size: var(--fs-h3); margin-bottom: 10px; }
</style>
