<script lang="ts">
  import AgentGate from '../lib/components/AgentGate.svelte';
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent, onResync } from '../lib/api';
  import { router, href, setQuery } from '../lib/router.svelte';
  import type { PersonSummary, Request, SearchHit, TagCount } from '../lib/types';
  import { personHref } from '../lib/people';
  import { cleanSnippet, debounce, highlight, requestAnnouncement, shortDate, time, dayLabel } from '../lib/format';
  import { prefs } from '../lib/prefs.svelte';
  import { toastError } from '../lib/ui.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import RequestCard from '../lib/components/RequestCard.svelte';
  import PastRequests from './search/PastRequests.svelte';
  import { SEARCH_LIMIT, dateRange, groupHits, hitPath, searchCapped } from '../lib/group';
  import { projects, loadProjects } from '../lib/projects.svelte';
  import { i18n, t, tn } from '../lib/i18n.svelte';
  import { memoHitLabel } from '../lib/memos';

  let query = $state(router.route.query.q ?? '');
  // Project filter (`?project=<id>`): the search, and a question to the AI, stay in its meetings.
  let projectId = $state(router.route.query.project ?? '');
  const scope = $derived(projectId ? Number(projectId) : undefined);
  // Tag filter (`?tag=<tag>`, #1034): only the meetings that carry it.
  let tag = $state(router.route.query.tag ?? '');
  let tagList = $state<TagCount[]>([]);
  let hits = $state<SearchHit[]>([]);
  // People whose name matches the query (#1035): a link to their page.
  let people = $state<PersonSummary[]>([]);
  let searched = $state('');
  let aiReq = $state<Request | null>(null);
  /** Read out by screen readers when the AI answers or fails (#289). */
  let aiAnnouncement = $state('');
  let input: HTMLInputElement | undefined = $state();
  let askButton: HTMLButtonElement | undefined = $state();

  // The search as the address last had it, read from it or written to it: an address that says
  // something else was changed from outside (⌘K, Back, Forward).
  const addressKey = (q: string, project: string, label: string) => JSON.stringify([q, project, label]);
  let inAddress = untrack(() => addressKey(query, projectId, tag));

  // Each call to `run` takes a number: an answer (hits or error) is only shown if no newer
  // search, other query or other project, started meanwhile. An older, slower one is dropped.
  let seq = 0;
  async function run() {
    // Recherche différée arrivée après avoir quitté la page : ne pas toucher à l'URL.
    if (router.route.path !== '/search') return;
    const my = ++seq;
    const q = query.trim();
    inAddress = addressKey(q, projectId, tag);
    setQuery({ q: q || null, project: projectId || null, tag: tag || null });
    if (!q) {
      hits = [];
      people = [];
      searched = '';
      return;
    }
    try {
      void findPeople(q, my);
      const h = await api.search(q, scope, tag || undefined);
      if (my !== seq) return;
      hits = h;
      searched = q;
    } catch (e) {
      if (my === seq) toastError(e);
    }
  }
  /** The people whose name matches (#1035), apart from the hits: a failure here hides none of them. */
  async function findPeople(q: string, my: number) {
    try {
      const p = await api.findPeople(q);
      if (my === seq) people = p ?? [];
    } catch {
      if (my === seq) people = [];
    }
  }
  const runSoon = debounce(run, 200);

  // `/search?request=<id>` (menu bar menu, quick panel): answer to a request made outside a
  // meeting. Followed even when the page is already open.
  async function showRequest(id: string) {
    try {
      const r = (await api.recentRequests(200)).find((x) => x.id === id);
      if (r && router.route.query.request === id) aiReq = r;
    } catch (e) {
      toastError(e);
    }
  }
  $effect(() => {
    const id = router.route.query.request;
    if (id) untrack(() => showRequest(id));
  });

  // Follows the address while the page is open. A `q`, `project` or `tag` it did not write itself
  // is shown and searched; its own writes are not, so what is being typed is left alone.
  // `ask=1` (⌘K, « Demander à Khairan »): the question is ready and « Demander à l’IA » has the
  // focus, one Enter from being asked. Nothing is sent from here: it uses the user's quota.
  async function follow(q: string, project: string, label: string, ask: boolean) {
    if (addressKey(q, project, label) !== inAddress || (ask && q !== query)) {
      query = q;
      projectId = project;
      tag = label;
      void run();
    }
    if (!ask) return;
    setQuery({ ask: null });
    await tick();
    askButton?.focus();
  }
  $effect(() => {
    const { path, query: params } = router.route;
    if (path !== '/search') return;
    const { q = '', project = '', tag: label = '', ask } = params;
    untrack(() => void follow(q, project, label, !!ask));
  });

  onMount(() => {
    if (!projects.loaded) loadProjects();
    api.listTags().then(
      (l) => (tagList = l ?? []),
      () => {},
    );
    if (query) run();
    input?.focus();
    const uns = [
      onEvent('steno://request', (r) => {
        if (aiReq && r.id === aiReq.id) {
          aiAnnouncement = requestAnnouncement(aiReq, r) ?? aiAnnouncement;
          aiReq = r;
        }
      }),
      // The answer may have arrived while the event stream was down.
      onResync(() => void refreshAiReq()),
    ];
    return () => {
      // A search still waiting would write its words over the next ones if the page opens again.
      runSoon.cancel();
      uns.forEach((u) => u());
    };
  });

  async function refreshAiReq() {
    const id = aiReq?.id;
    if (!id) return;
    try {
      const r = (await api.recentRequests(200)).find((x) => x.id === id);
      if (r && aiReq?.id === id) {
        aiAnnouncement = requestAnnouncement(aiReq, r) ?? aiAnnouncement;
        aiReq = r;
      }
    } catch {
      // The next event or reconnection updates it.
    }
  }

  function closeAi() {
    aiReq = null;
    if (router.route.query.request) setQuery({ request: null });
  }

  // A question being sent: a second click before the core answers would queue it twice.
  let sending = $state(false);
  async function askAi() {
    const q = query.trim();
    if (!q || sending) return;
    sending = true;
    try {
      aiReq = await api.askHistory(q, scope);
      // Refused at once (read-only policy, confidential project): said now, not again on its event.
      aiAnnouncement = requestAnnouncement(undefined, aiReq) ?? '';
    } catch (e) {
      toastError(e);
    } finally {
      sending = false;
    }
  }

  const groups = $derived(groupHits(hits));
  const meetingGroups = $derived(groups.filter((g) => g.kind === 'meeting'));
  const memoHits = $derived(hits.filter((h) => h.kind === 'memo' || h.kind === 'memo_file').length);
  // The dates are those of the meetings found, not of the notes.
  const range = $derived(dateRange(meetingGroups));
  /** « in 2 meetings », « in 1 meeting and the notes »: where the results are. */
  const inWhat = $derived(
    !memoHits
      ? tn(meetingGroups.length, 'dans {n} réunion', 'dans {n} réunions')
      : meetingGroups.length
        ? `${tn(meetingGroups.length, 'dans {n} réunion', 'dans {n} réunions')} ${t('et les notes')}`
        : t('dans les notes'),
  );
  const capped = $derived(searchCapped(hits));
  // With people found, only meetings and notes are missing (#1367).
  const nothing = $derived(
    people.length
      ? t('Aucune réunion ni note pour « {q} ».', { q: searched })
      : t('Aucun résultat pour « {q} ».', { q: searched }),
  );
  // Said by screen readers once a search answered (`searched` and `hits` change together).
  const resultsStatus = $derived(
    !searched
      ? ''
      : hits.length
        ? `${tn(hits.length, '{n} résultat', '{n} résultats')} ${inWhat}`
        : nothing,
  );

</script>

{#snippet intro()}
  <div class="empty">
    <Icon name="search" size={24} stroke={1.5} />
    <p>{t('Recherche plein texte dans toutes les transcriptions et tous les comptes rendus.')}</p>
    <p class="small">{t('Les phrases privées ne sont jamais indexées dans les résultats.')}</p>
  </div>
{/snippet}

<div class="page scroll">
  <div class="inner">
    <header class="head">
      <h1>{t('Recherche')}</h1>
      <p class="muted small">{t('Titres, transcriptions, comptes rendus, notes et extraits de toutes vos réunions.')}</p>
    </header>
    <form class="bar row" onsubmit={(e) => { e.preventDefault(); run(); }}>
      <label class="searchbox">
        <Icon name="search" size={17} />
        <input
          bind:this={input}
          data-search
          type="search"
          bind:value={query}
          oninput={runSoon}
          placeholder={t('Mot, ticket (APP-1234), service, personne…')}
          aria-label={t('Rechercher dans toutes les réunions')}
        />
        {#if prefs.slashSearch}<kbd>/</kbd>{/if}
      </label>
      {#if projects.list.length}
        <select class="input projsel" bind:value={projectId} onchange={run} aria-label={t('Projet')}>
          <option value="">{t('Tous les projets')}</option>
          {#each projects.list as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
        </select>
      {/if}
      {#if tagList.length || tag}
        <select class="input projsel" bind:value={tag} onchange={run} aria-label={t('Étiquette')}>
          <option value="">{t('Toutes les étiquettes')}</option>
          {#if tag && !tagList.some((x) => x.tag.toLowerCase() === tag.toLowerCase())}<option value={tag}>{tag}</option>{/if}
          {#each tagList as x (x.tag)}<option value={x.tag}>{x.tag}</option>{/each}
        </select>
      {/if}
      <AgentGate align="end">
        {#snippet children(off)}
          <!-- A held Enter (the one that chose the ⌘K entry) must not ask. -->
          <button type="button" class="btn aibtn" bind:this={askButton} onkeydown={(e) => { if (e.key === 'Enter' && e.repeat) e.preventDefault(); }} onclick={askAi} disabled={off || !query.trim() || sending} title={off ? undefined : t('Poser la question à l’agent IA, qui lit l’historique via le serveur MCP Khairan')}>
            <Icon name="ask" size={15} />{t('Demander à l’IA')}
          </button>
        {/snippet}
      </AgentGate>
    </form>

    <p class="sr-only" role="status" data-request-status>{aiAnnouncement}</p>
    {#if aiReq}
      <section class="ai">
        <div class="row"><h2 class="label grow">{t('Réponse de l’IA')}</h2><button class="btn ghost sm icon" onclick={closeAi} aria-label={t('Fermer la réponse')}><Icon name="x" size={13} /></button></div>
        <RequestCard req={aiReq} />
      </section>
    {/if}

    <p class="sr-only" role="status">{resultsStatus}</p>
    {#if searched && people.length}
      <section class="people" aria-labelledby="people-title">
        <h2 id="people-title" class="label">{t('Personnes')}</h2>
        <ul class="row wrap">
          {#each people as p (p.key)}
            <li>
              <a class="person" href={personHref(p.key)}>
                <Icon name="user" size={13} />
                <span>{p.name}</span>
                <span class="faint small tnum">{tn(p.meetings, '{n} réunion', '{n} réunions')}</span>
              </a>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <!-- With no result, the empty state below says it (#1267). -->
    {#if searched && hits.length}
      <p class="faint small count tnum">{tn(hits.length, '{n} résultat', '{n} résultats')} {inWhat}</p>
      {#if capped}<p class="faint small count">{t('Seuls les {n} résultats les plus pertinents de chaque type sont affichés : affinez la recherche pour voir les autres.', { n: SEARCH_LIMIT })}</p>{/if}
    {/if}

    {#each groups as g (g.id)}
      <section class="group">
        {#if g.kind === 'memo'}
          <div class="gtitle row">
            <span class="gic" aria-hidden="true"><Icon name="notes" size={14} /></span>
            <span class="grow ellipsis">{t('Notes')}</span>
          </div>
        {:else}
          <a class="gtitle row" href={href(`/meetings/${g.id}`)}>
            <span class="gic" aria-hidden="true"><Icon name="meetings" size={14} /></span>
            <span class="grow ellipsis">{@html highlight(g.title ?? t('Réunion sans titre'), searched)}</span>
            <span class="faint small tnum">{dayLabel(g.started_at)} · {time(g.started_at)}</span>
            <Icon name="chevron" size={13} />
          </a>
        {/if}
        {#if g.hits.length}<ul>
          {#each g.hits as h, i (i)}
            <li>
              <a class="hit" href={href(hitPath(h, searched))}>
                <span class="kind" class:rep={h.kind !== 'segment'}>{h.kind === 'report' ? t('Compte rendu') : h.kind === 'note' || h.kind === 'memo' ? t('Note') : h.kind === 'memo_file' ? t('Pièce jointe') : h.kind === 'extract' ? t('Extrait') : h.ts ? time(h.ts) : t('Transcription')}</span>
                <span class="snip">{#if h.kind === 'memo'}<strong class="mtitle">{memoHitLabel(h, i18n.lang)}</strong>{' '}{:else if h.kind === 'memo_file'}<strong class="mtitle">{memoHitLabel(h, i18n.lang)}</strong>{#if h.file_name}{' '}<span class="mfile">· {h.file_name}</span>{/if}{' '}{/if}{@html highlight(cleanSnippet(h.snippet, searched), searched)}</span>
              </a>
            </li>
          {/each}
        </ul>{/if}
      </section>
    {:else}
      {#if searched}
        <div class="empty">
          <Icon name="search" size={24} stroke={1.5} />
          <p>{nothing}</p>
          <p class="small">{t('Essayez « Demander à l’IA » pour une question formulée.')}</p>
        </div>
      {:else if query.trim()}
        {@render intro()}
      {:else}
        <PastRequests projectId={scope} hidden={aiReq?.id} empty={intro} />
      {/if}
    {/each}
    {#if range}<p class="faint tiny tnum">{t('Dates : {from} → {to}', { from: shortDate(range.from), to: shortDate(range.to) })}</p>{/if}
  </div>
</div>

<style>
  .projsel { width: auto; max-width: 200px; }
  .page { height: 100%; }
  .inner { max-width: 860px; padding: 32px 40px 56px; }
  .head { display: flex; flex-direction: column; gap: 4px; }
  /* The field has its own row, for what is typed; the filters and the button go under it (#1286). */
  .bar { gap: 10px; margin: 18px 0 22px; flex-wrap: wrap; }
  /* The last one (the button, or what greys it out) stays on the right. */
  .bar > :global(:last-child) { margin-left: auto; }
  .searchbox {
    flex-basis: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 10px 0 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--field-border);
    box-shadow: var(--shadow-md);
    color: var(--text-3);
    transition: border-color var(--t-fast) var(--ease), box-shadow var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .searchbox:focus-within { border-color: var(--focus); box-shadow: var(--field-ring), var(--shadow-md); color: var(--accent-text); }
  .searchbox input { flex: 1; border: 0; outline: 0; background: transparent; font: inherit; font-size: 15px; color: var(--text); }
  .searchbox input::placeholder { color: var(--text-3); }
  .aibtn { height: 44px; padding: 0 16px; border-radius: 12px; background: var(--accent-soft); color: var(--accent-text); border-color: transparent; box-shadow: none; }
  .aibtn:hover:not(:disabled) { background: var(--accent-soft-2); border-color: transparent; }
  .ai { margin-bottom: 24px; animation: appear var(--t) var(--ease); }
  .ai .label { margin-bottom: 8px; }
  .count { margin-bottom: 10px; }
  .people { margin-bottom: 18px; }
  .people .label { margin-bottom: 8px; }
  .people ul { gap: 8px; padding: 0; }
  .person { display: inline-flex; align-items: center; gap: 7px; height: 30px; padding: 0 12px; border-radius: var(--r-pill); border: 1px solid var(--line); background: var(--surface); color: inherit; text-decoration: none; box-shadow: var(--shadow-sm); }
  .person :global(.icon) { color: var(--text-3); }
  .person:hover { background: var(--hover); color: var(--accent-text); }
  .group {
    margin-bottom: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
    box-shadow: var(--shadow-sm);
    overflow: hidden;
    animation: appear var(--t) var(--ease) both;
  }
  .gtitle { padding: 11px 14px; font-weight: 600; text-decoration: none; color: inherit; border-bottom: 1px solid var(--line); gap: 10px; transition: background var(--t-fast) var(--ease); }
  .gtitle:last-child { border-bottom: 0; }
  .gtitle > :global(.icon:last-child) { color: var(--text-3); }
  .gtitle:hover { background: var(--hover); }
  .gic { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; background: var(--accent-soft); color: var(--accent-text); flex: none; }
  ul { list-style: none; margin: 0; padding: 6px 0; }
  .hit { display: grid; grid-template-columns: 104px 1fr; gap: 12px; padding: 7px 14px; text-decoration: none; color: inherit; transition: background var(--t-fast) var(--ease); }
  .hit:hover { background: var(--hover); }
  .kind {
    justify-self: start;
    height: 20px;
    padding: 0 8px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    font-size: var(--fs-micro);
    font-weight: 500;
    color: var(--text-2);
    background: var(--surface-2);
    font-variant-numeric: tabular-nums;
    margin-top: 1px;
  }
  .kind.rep { background: var(--accent-soft); color: var(--accent-text); }
  .mtitle { color: var(--text); font-weight: 600; }
  .snip { line-height: 1.55; color: var(--text-2); font-size: 13.5px; }
</style>
