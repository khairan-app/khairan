<script lang="ts">
  // The project's actions, with their filter, corrections and the agent's check.
  import { tick } from 'svelte';
  import { actionChange } from '../../lib/actionUndo';
  import { api, openExternal } from '../../lib/api';
  import { href } from '../../lib/router.svelte';
  import type { Action, ProjectDetail } from '../../lib/types';
  import { dayLabel } from '../../lib/format';
  import { CHECK_LABEL, overdueFirst } from '../../lib/group';
  import { t, tk } from '../../lib/i18n.svelte';
  import { refocusList, toastError } from '../../lib/ui.svelte';
  import { initial, ownerName, speakerColor } from '../../lib/components/speakers';
  import type { Corrections } from '../../lib/corrections.svelte';
  import AgentGate from '../../lib/components/AgentGate.svelte';
  import DueDate from '../../lib/components/DueDate.svelte';
  import EditButton from '../../lib/components/EditButton.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import ItemEditor from '../../lib/components/ItemEditor.svelte';
  import ActionSuggestion from '../../lib/components/ActionSuggestion.svelte';
  import SourceLinks from '../../lib/components/SourceLinks.svelte';
  import StillRelevant from '../../lib/components/StillRelevant.svelte';
  import { hasSource } from '../../lib/sources';
  import JobNote from './JobNote.svelte';

  let {
    project,
    actions,
    actionStatus = $bindable(),
    corrections,
    checking,
    checkActions,
    reload,
  }: {
    project: ProjectDetail;
    actions: Action[];
    actionStatus: 'open' | 'done' | 'all';
    corrections: Corrections;
    checking: boolean;
    checkActions: () => void;
    reload: () => Promise<unknown>;
  } = $props();

  const openActions = $derived(actions.filter((a) => a.status === 'open'));
  const filtered = $derived(overdueFirst(actionStatus === 'all' ? actions : actions.filter((a) => a.status === actionStatus)));
  // Listed apart (#1664): open for a month, with no date and not a word of them.
  const current = $derived(filtered.filter((a) => !(a.ask_again && a.status === 'open')));
  const asked = $derived(filtered.filter((a) => a.ask_again && a.status === 'open'));
  const shownActions = $derived([...current, ...asked]);
  const ownerNames = $derived([...new Set(actions.filter((a) => a.owner).map((a) => ownerName(a)))]);

  const CHECK_FAILED = tk('Échec de la dernière vérification : {error}');
  async function dismissCheck(a: Action) {
    try {
      await api.dismissActionCheck(a.id);
      a.check = undefined;
    } catch (e) {
      toastError(e);
    }
  }

  let actionList: HTMLElement | undefined = $state();
  let actionFilter: HTMLSelectElement | undefined = $state();
  let actionAnnouncement = $state('');

  async function toggleAction(a: Action, done: boolean) {
    const index = shownActions.indexOf(a);
    const offerUndo = actionChange(a, done);
    try {
      await api.setActionStatus(a.id, done ? 'done' : 'open');
      a.status = done ? 'done' : 'open';
      // Emptied first so that the same message twice is read twice.
      actionAnnouncement = '';
      // The message is read by screen readers: the status region only speaks without one (a
      // reopened action that stays in view).
      if (done || actionStatus === 'done') offerUndo();
      else {
        await tick();
        actionAnnouncement = t('Action rouverte.');
      }
      // With a status filter the row leaves the list at once: the focus goes on to the next
      // action instead of falling back to the top of the window (issue #291).
      await refocusList(actionList, 'input.tick', index, actionFilter);
    } catch (e) {
      toastError(e);
    }
  }

  /** Puts the focus back on an action, after its « Annuler ». */
  export const focusAction = (id: number) => refocusList(actionList, `input[data-action="${id}"]`, 0);
</script>

{#snippet row(a: Action)}
  <li class:done={a.status === 'done'}>
    {#if corrections.editing === `action-${a.id}`}
      <ItemEditor kind="action" text={a.text} owner={a.owner ? ownerName(a) : ''} due={a.due} owners={ownerNames}
        onsave={(change) => corrections.saveAction(a.id, change)} oncancel={() => corrections.close()} onremove={() => corrections.removeAction(a.id)} />
    {:else}
    <input class="tick" data-action={a.id} type="checkbox" checked={a.status === 'done'} onchange={(e) => toggleAction(a, e.currentTarget.checked)} aria-label={t('Fait : {text}', { text: a.text })} />
    <div class="grow">
      <p class="txt">{a.text}</p>
      <p class="sub small"><a href={href(`/meetings/${a.meeting_id}`)}><Icon name="meetings" size={12} />{a.meeting_title ?? t('Réunion')}</a>{#if a.meeting_started_at}<span class="sep">·</span>{dayLabel(a.meeting_started_at)}{/if}</p>
      {#if hasSource(a.source)}<p class="src-row"><SourceLinks mode="link" meetingId={a.meeting_id} source={a.source} label={a.text} /></p>{/if}
      {#if a.said_done && a.status === 'open'}
        <ActionSuggestion action={a} said={a.said_done} tick={() => toggleAction(a, true)} {reload} />
      {:else if a.check && a.status === 'open'}
        <div class="check {a.check.status}" role="group" aria-label={t('Vérification de l’agent')}>
          <span class="cbadge">{t(CHECK_LABEL[a.check.status])}</span>
          <span class="evidence">{a.check.evidence || t('Pas de preuve donnée.')}</span>
          <span class="cacts">
            {#if a.check.url}<button class="btn ghost sm" onclick={() => openExternal(a.check!.url!)} title={a.check.url}><Icon name="external" size={11} />{t('Voir')}</button>{/if}
            {#if a.check.status === 'done'}<button class="btn sm" onclick={() => toggleAction(a, true)}><Icon name="check" size={11} />{t('Marquer faite')}</button>{/if}
            <button class="btn ghost sm" onclick={() => dismissCheck(a)} aria-label={t('Écarter la vérification de « {text} »', { text: a.text })}>{t('Écarter')}</button>
          </span>
          {#if a.check.stale}
            <p class="stale-note" data-check-stale>{t('Cette vérification a peut-être lu une note devenue confidentielle : elle n’est plus partagée ni envoyée aux agents.')}</p>
          {/if}
        </div>
      {/if}
      {#if a.ask_again && a.status === 'open'}<StillRelevant action={a} {corrections} {reload} />{/if}
    </div>
    <div class="row-meta">
      <span class="owner">{#if a.owner}<span class="avatar xs" style="--c: {speakerColor(a.owner)}" aria-hidden="true">{initial(ownerName(a))}</span>{/if}{ownerName(a)}</span>
      <DueDate action={a} />
      <EditButton key="action-{a.id}" text={a.text} onclick={() => corrections.open(`action-${a.id}`)} />
    </div>
    {/if}
  </li>
{/snippet}

<div class="row filters">
  <select class="input" bind:value={actionStatus} bind:this={actionFilter} aria-label={t('Statut')}>
    <option value="open">{t('À faire')}</option>
    <option value="done">{t('Faites')}</option>
    <option value="all">{t('Toutes')}</option>
  </select>
  <span class="grow"></span>
  {#if openActions.length}
    <AgentGate align="end">
      {#snippet children(off)}
        <button class="btn sm" onclick={checkActions} disabled={off || checking} title={off ? undefined : t('L’agent cherche dans les dépôts et connecteurs du projet si chaque action est faite. Il ne modifie rien.')}>
          <Icon name="search" size={13} />{checking ? t('Vérification…') : t('Vérifier avec l’agent')}
        </button>
      {/snippet}
    </AgentGate>
  {/if}
</div>
{#if openActions.length}<JobNote job={project.check_job} failed={CHECK_FAILED} />{/if}
<p class="sr-only" role="status">{actionAnnouncement}</p>
{#if shownActions.length}
  <div bind:this={actionList}>
    {#if current.length}<ul class="list">{#each current as a (a.id)}{@render row(a)}{/each}</ul>{/if}
    {#if asked.length}
      <section class="asked" aria-labelledby="asked-h">
        <h2 id="asked-h">{t('Toujours d’actualité ?')}</h2>
        <p class="small faint">{t('Ouvertes depuis plus d’un mois, sans échéance ni nouvelles.')}</p>
        <ul class="list">{#each asked as a (a.id)}{@render row(a)}{/each}</ul>
      </section>
    {/if}
  </div>
{:else}
  <div class="empty"><Icon name="check" size={24} stroke={1.5} /><p>{actionStatus === 'open' ? t('Aucune action en attente.') : t('Aucune action.')}</p></div>
{/if}

<style>
  .sub { color: var(--text-3); font-size: var(--fs-meta); margin-top: 2px; display: flex; align-items: center; flex-wrap: wrap; }
  .sub a { color: var(--text-2); text-decoration: none; display: inline-flex; align-items: center; gap: 5px; }
  .sep { margin: 0 6px; }
  .src-row { margin: 3px 0 0 -6px; }
  .asked { margin-top: 24px; }
  .asked h2 { font-size: 13px; font-weight: 600; }
  .asked > p { margin: 2px 0 8px; }
  .filters { margin-bottom: 12px; gap: 8px; align-items: center; }
  .check { margin-top: 8px; padding: 8px 10px; border-radius: 8px; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: var(--fs-meta); }
  .check.done { background: var(--accent-soft); box-shadow: none; }
  .cbadge { font-weight: 600; color: var(--text-2); }
  .check.done .cbadge { color: var(--accent-text); }
  .stale-note { flex-basis: 100%; margin: 2px 0 0; color: var(--warn); font-size: var(--fs-meta); }
  .evidence { color: var(--text-2); flex: 1 1 220px; min-width: 0; overflow-wrap: anywhere; }
  .cacts { display: inline-flex; flex-wrap: wrap; justify-content: flex-end; gap: 4px; margin-left: auto; }
  .filters .input { width: auto; height: 30px; font-size: 12.5px; }
  .list { list-style: none; margin: 0; padding: 4px 0; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); overflow: hidden; }
  .list li { display: flex; align-items: flex-start; gap: 14px; padding: 12px 16px; border-top: 1px solid var(--line); }
  .list li:first-child { border-top: 0; }
  /* In a narrow panel the owner, date and pencil go under the text, together (#1290). */
  .list li { flex-wrap: wrap; }
  .list li > .grow { flex: 1 1 130px; min-width: 0; }
  .row-meta { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 4px 14px; min-width: 0; margin-left: auto; }
  .txt { font-size: var(--fs-body); line-height: 1.45; }
  li.done .txt { color: var(--text-3); text-decoration: line-through; }
  .owner { display: inline-flex; align-items: center; gap: 7px; min-width: 100px; justify-content: flex-end; color: var(--text-2); font-size: 12.5px; }
  .avatar.xs { width: 20px; height: 20px; font-size: var(--fs-micro); }
</style>
