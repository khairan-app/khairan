<script lang="ts">
  // « Actions »: what is left to do in order of date, and the decisions taken.
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { speakerName } from '../../lib/components/speakers';
  import { t } from '../../lib/i18n.svelte';
  import { pickable, projectName, projects } from '../../lib/projects.svelte';
  import { hasSource } from '../../lib/sources';
  import type { Action, ActionFilter, Decision } from '../../lib/types';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import { onActions, ticked } from '../actionChanges';
  import ActionLine from '../components/ActionLine.svelte';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import { dayName, grouped } from '../days';
  import { groupByDue } from '../due';
  import { push } from '../nav.svelte';
  import { nearEnd } from '../seen';

  let view = $state<'actions' | 'decisions'>('actions');
  let status = $state<'open' | 'done' | 'all'>('open');
  let owner = $state('');
  let project = $state<number | null>(null);
  let actions = $state.raw<Action[] | null>(null);
  let decisions = $state.raw<Decision[] | null>(null);
  let owners = $state.raw<string[]>([]);
  /** Drawn a hundred at a time: years of decisions are not all laid out for the first ones. */
  const STEP = 100;
  let room = $state(STEP);

  let seq = 0;
  async function load() {
    const my = ++seq;
    const f: ActionFilter = {};
    if (status !== 'all') f.status = status;
    if (owner) f.owner = owner;
    if (project !== null) f.projectId = project;
    try {
      const [a, d] = await Promise.all([api.listActions(f), api.listDecisions(undefined, project ?? undefined)]);
      if (my === seq) [actions, decisions] = [a, d];
    } catch (e) {
      if (my !== seq) return;
      actions ??= [];
      decisions ??= [];
      toastError(e);
    }
  }
  const readOwners = () => void api.listActions({}).then((l) => (owners = [...new Set(l.map((a) => a.owner).filter((o): o is string => !!o))].sort()), () => {});
  $effect(() => {
    void [status, owner, project];
    untrack(() => {
      room = STEP;
      void load();
    });
  });
  onMount(() => {
    readOwners();
    let later: ReturnType<typeof setTimeout> | undefined;
    const again = () => {
      clearTimeout(later);
      later = setTimeout(() => {
        void load();
        readOwners();
      }, 250);
    };
    const offs = [
      onEvent('steno://meetings', again),
      onEvent('steno://report', again),
      onActions((id, how) => {
        const next = actions && ticked(actions, id, how);
        if (next) actions = next;
        else void load();
      }),
    ];
    return () => {
      for (const off of offs) off();
      clearTimeout(later);
    };
  });

  const groups = $derived(groupByDue((actions ?? []).slice(0, room)));
  const days = $derived(grouped((decisions ?? []).slice(0, room), (d) => dayName(d.created_at)));
  const STATUS = $derived({ open: t('À faire'), done: t('Terminées'), all: t('Toutes') });

  async function choose<T extends string>(title: string, options: { value: T; label: string }[], value: T): Promise<T> {
    return ((await selectDialog({ title, label: title, options, value })) as T | null) ?? value;
  }
  const byStatus = async () => (status = await choose(t('État'), Object.entries(STATUS).map(([value, label]) => ({ value: value as typeof status, label })), status));
  const byOwner = async () => (owner = await choose(t('Pour qui'), [{ value: '', label: t('Tout le monde') }, ...owners.map((o) => ({ value: o, label: speakerName(o, []) }))], owner));
  async function byProject() {
    const chosen = await choose(t('Projets'), [{ value: '', label: t('Tous les projets') }, ...pickable(projects.list, project).map((p) => ({ value: String(p.id), label: p.name }))], project === null ? '' : String(project));
    project = chosen ? Number(chosen) : null;
  }
  const filtered = $derived(owner !== '' || project !== null);
  function clear() {
    owner = '';
    project = null;
  }
</script>

{#snippet chip(label: string, on: boolean, run: () => void)}
  <button type="button" class="cp f tap" class:chosen={on} aria-haspopup="dialog" onclick={run}><span>{label}</span><Ico name="chevdown" size={14} stroke={2} /></button>
{/snippet}

<div class="pg-top"><h1 class="t1">{t('Actions')}</h1></div>
<div class="seg2" role="tablist" aria-label={t('Actions ou décisions')}>
  <button type="button" class="tap" role="tab" aria-selected={view === 'actions'} onclick={() => ((view = 'actions'), (room = STEP))}>{t('Actions')}</button>
  <button type="button" class="tap" role="tab" aria-selected={view === 'decisions'} onclick={() => ((view = 'decisions'), (room = STEP))}>{t('Décisions')}</button>
</div>
<div class="cps" role="group" aria-label={t('Filtrer')}>
  {#if view === 'actions'}
    {@render chip(STATUS[status], status !== 'open', byStatus)}
    {@render chip(owner ? speakerName(owner, []) : t('Tout le monde'), !!owner, byOwner)}
  {/if}
  {@render chip(projectName(projects.list, project) ?? t('Projets'), project !== null, byProject)}
</div>

{#if view === 'actions'}
  {#if !actions}
    <Late />
  {:else if !actions.length}
    <Empty icon="actions" title={status === 'open' ? t('Aucune action en attente.') : t('Aucune action.')} text={filtered ? undefined : t('Les actions des comptes rendus arrivent dans cette liste.')}>
      {#if filtered}<button type="button" class="bt" style="margin-top: 20px" onclick={clear}>{t('Tout afficher')}</button>{/if}
    </Empty>
  {:else}
    {#each groups as g (g.key)}
      <h2 class="st up" class:late={g.key === 'late'}>{g.name}</h2>
      <div class="cd">{#each g.items as a (a.id)}<ActionLine action={a} show="avatar" />{/each}</div>
    {/each}
  {/if}
{:else if !decisions}
  <Late />
{:else if !decisions.length}
  <Empty icon="flag" title={t('Aucune décision pour l’instant.')} text={t('Les décisions des comptes rendus arrivent dans cette liste.')} />
{:else}
  {#each days as g, i (i)}
    <h2 class="st up">{g.name}</h2>
    <div class="cd">
      {#each g.items as d (d.id)}
        <button type="button" class="dec" onclick={() => push({ kind: 'meeting', id: d.meeting_id, ...(hasSource(d.source) ? { segment: d.source.segment_ids[0] } : {}) })}><b>{d.text}</b><small>{d.meeting_title ?? t('Réunion')}</small></button>
      {/each}
    </div>
  {/each}
{/if}
{#if (view === 'actions' ? (actions ?? []) : (decisions ?? [])).length > room}{#key room}<div use:nearEnd={() => (room += STEP)} style="height: 1px"></div>{/key}{/if}

<style>
  .chosen { border-color: var(--accent-line) !important; background: var(--accent-soft) !important; color: var(--accent-text) !important; }
  .dec { position: relative; display: block; width: 100%; min-height: var(--touch); padding: 12px 15px 13px 38px !important; }
  .dec::before { content: ''; position: absolute; left: 17px; top: calc(12px + 0.7em); width: 8px; height: 8px; border-radius: 1.5px; background: var(--accent); transform: rotate(45deg); }
  .dec b { display: block; font-size: 1.6rem; line-height: 1.4; font-weight: 500; overflow-wrap: anywhere; }
  .dec small { display: block; margin-top: 2px; font-size: 1.35rem; color: var(--text-2); }
</style>
