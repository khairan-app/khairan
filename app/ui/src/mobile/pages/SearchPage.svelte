<script lang="ts">
  // The search: in the meetings, the notes and the actions of this phone.
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api';
  import { highlight } from '../../lib/format';
  import { hitPath, SEARCH_LIMIT, searchCapped } from '../../lib/group';
  import { i18n, t } from '../../lib/i18n.svelte';
  import { navigate } from '../../lib/router.svelte';
  import type { Action, SearchHit } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { onActions, ticked } from '../actionChanges';
  import ActionLine from '../components/ActionLine.svelte';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import { nearDay } from '../days';
  import { toField } from '../focus';
  import { back, isBeside, type Entry, type Page } from '../nav.svelte';
  import { tn } from '../numbers';
  import { actionsWith, resultsOf, type Result } from '../results';

  let { entry, page }: { entry: Entry; page: Extract<Page, { kind: 'search' }> } = $props();
  let query = $state(untrack(() => page.query ?? ''));
  let only = $state<'all' | 'meetings' | 'notes' | 'actions'>(untrack(() => (page.of === 'memo' ? 'notes' : page.of === 'meeting' ? 'meetings' : 'all')));
  /** The words the results shown answer. */
  let asked = $state('');
  let hits = $state.raw<SearchHit[]>([]);
  let all = $state.raw<Action[]>([]);
  let input: HTMLInputElement | undefined = $state();

  const found = $derived(resultsOf(hits, i18n.lang));
  const actions = $derived(actionsWith(all, asked));
  const count = $derived({ meetings: found.meetings.length, notes: found.notes.length, actions: actions.length });
  const total = $derived(count.meetings + count.notes + count.actions);

  let seq = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  async function run() {
    clearTimeout(timer);
    const my = ++seq;
    const q = query.trim();
    if (!q) {
      hits = [];
      asked = '';
      return;
    }
    try {
      const h = await api.search(q);
      if (my === seq) [hits, asked] = [h, q];
    } catch (e) {
      if (my === seq) toastError(e);
    }
  }
  function soon() {
    clearTimeout(timer);
    timer = setTimeout(() => void run(), 200);
  }
  const readActions = () => void api.listActions({}).then((l) => (all = l), () => {});
  onMount(() => {
    // Once the page has kept what opened it.
    void tick().then(() => input?.focus());
    readActions();
    if (query) void run();
    const off = onActions((id, how) => {
      const next = ticked(all, id, how);
      if (next) all = next;
      else readActions();
    });
    return () => {
      off();
      clearTimeout(timer);
      seq++;
    };
  });
  const open = (r: Result) => navigate(hitPath(r.hit, asked));
  const CHIPS = $derived([
    { of: 'all', name: t('Tout'), icon: '', n: total },
    { of: 'meetings', name: t('Réunions'), icon: 'meetings', n: count.meetings },
    { of: 'notes', name: t('Notes'), icon: 'notes', n: count.notes },
    { of: 'actions', name: t('Actions'), icon: 'actions', n: count.actions },
  ] as const);
  const here = $derived(only === 'all' ? total : count[only]);
</script>

{#snippet results(kind: 'meeting' | 'note', list: Result[])}
  <ul class="plain lst">
    {#each list as r (r.key)}
      <li class="ln">
        <button type="button" data-slide aria-current={isBeside(kind, kind === 'note' ? Number(r.key) : r.key)} onclick={() => open(r)}>
          <span class="it"><b>{@html highlight(r.title, asked)}</b><time datetime={r.at}>{nearDay(r.at)}</time>{#if r.text}<p class="wide">{@html highlight(r.text, asked)}</p>{/if}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<form class="pg-top bar" role="search" data-entry={entry.key} onsubmit={(e) => { e.preventDefault(); void run(); input?.blur(); }}>
  <div class="srch" use:toField><Ico name="search" size={19} stroke={1.9} /><input bind:this={input} type="search" bind:value={query} oninput={soon} placeholder={t('Rechercher')} enterkeyhint="search" autocapitalize="off" autocomplete="off" /></div>
  <button type="button" class="tap off" onclick={() => back()}>{t('Annuler')}</button>
</form>
{#if asked}
  <div class="cps" role="group" aria-label={t('Où chercher')}>
    {#each CHIPS as c (c.of)}
      <button type="button" class="cp f tap" class:on={only === c.of} aria-pressed={only === c.of} onclick={() => (only = c.of)}>{#if c.icon}<Ico name={c.icon} size={15} stroke={1.8} />{/if}{c.name} {c.n}</button>
    {/each}
  </div>
  <p class="sr-only" role="status">{tn(here, '{n} résultat', '{n} résultats')}</p>
  {#if !here}
    <Empty icon="search" title={t('Aucun résultat pour « {q} ».', { q: asked })}>{#if total}<button type="button" class="bt" style="margin-top: 20px" onclick={() => (only = 'all')}>{t('Chercher partout')}</button>{/if}</Empty>
  {/if}
  {#if found.meetings.length && (only === 'all' || only === 'meetings')}<h2 class="st up">{t('Réunions')}</h2>{@render results('meeting', found.meetings)}{/if}
  {#if found.notes.length && (only === 'all' || only === 'notes')}<h2 class="st up">{t('Notes')}</h2>{@render results('note', found.notes)}{/if}
  {#if actions.length && (only === 'all' || only === 'actions')}
    <h2 class="st up">{t('Actions')}</h2>
    <div class="cd">{#each actions.slice(0, SEARCH_LIMIT) as a (a.id)}<ActionLine action={a} find={asked} />{/each}</div>
  {/if}
  {#if searchCapped(hits)}<p class="pp" style="padding-top: 18px">{t('Seuls les résultats les plus proches sont montrés. Ajoutez un mot pour préciser.')}</p>{/if}
{/if}

<style>
  .bar { gap: 14px; padding-bottom: 4px; }
  .bar .srch { flex: 1; width: auto; margin: 6px 0 0; min-width: 0; }
  .off { flex: none; margin-top: 6px !important; font-size: 1.65rem !important; color: var(--accent-text) !important; }
</style>
