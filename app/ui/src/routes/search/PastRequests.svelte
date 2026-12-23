<script lang="ts">
  // The past questions to the AI and their answers, latest first, while the search field is empty
  // (#1298). One page at a time; an answer opens on demand.
  import { onMount, untrack, type Snippet } from 'svelte';
  import { api, onEvent, onResync } from '../../lib/api';
  import type { Request } from '../../lib/types';
  import { dayLabel, time } from '../../lib/format';
  import { href } from '../../lib/router.svelte';
  import { live } from '../../lib/live.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import RequestCard from '../../lib/components/RequestCard.svelte';
  import { t } from '../../lib/i18n.svelte';

  // `hidden`: the request already on screen as « Réponse de l’IA », not listed a second time.
  let { projectId, hidden, empty }: { projectId?: number; hidden?: string; empty: Snippet } = $props();

  const PAGE = 20;
  // The most `recent_requests` answers in one call, less the one asked to know if there are more.
  const MOST = 199;
  let list = $state<Request[] | null>(null);
  let more = $state(false);
  let loadingMore = $state(false);
  const shown = $derived(list?.filter((r) => r.id !== hidden) ?? []);
  // An answer for another project, or older than a later reload, is dropped.
  let seq = 0;

  /** Reads the list again, as long as it already is. */
  async function load() {
    const my = ++seq;
    const size = Math.min(Math.max(list?.length ?? 0, PAGE), MOST);
    try {
      const page = (await api.recentRequests(size + 1, projectId)) ?? [];
      if (my !== seq) return;
      list = page.slice(0, size);
      more = page.length > size;
    } catch (e) {
      if (my === seq) toastError(e);
    }
  }

  async function loadMore() {
    const before = list?.at(-1)?.id;
    if (!before || loadingMore) return;
    const my = seq;
    loadingMore = true;
    try {
      const page = (await api.recentRequests(PAGE + 1, projectId, before)) ?? [];
      if (my !== seq || !list) return;
      list = [...list, ...page.slice(0, PAGE)];
      more = page.length > PAGE;
    } catch (e) {
      toastError(e);
    } finally {
      loadingMore = false;
    }
  }

  $effect(() => {
    void projectId;
    untrack(() => {
      list = null;
      void load();
    });
  });

  onMount(() => {
    // The meeting being listened to turned confidential (its events do not always say it).
    let confidential = live.s.meeting?.confidential ?? false;
    const uns = [
      onEvent('steno://live', (s) => {
        const c = s.meeting?.confidential ?? false;
        if (c === confidential) return;
        confidential = c;
        void load();
      }),
      onEvent('steno://request', (r) => {
        const i = list?.findIndex((x) => x.id === r.id) ?? -1;
        if (list && i >= 0) list[i] = r;
        else void load();
      }),
      // A meeting or a project turned confidential, moved or deleted: its questions leave.
      onEvent('steno://meetings', () => void load()),
      onResync(() => void load()),
    ];
    return () => uns.forEach((u) => u());
  });
</script>

{#if shown.length || more}
  <section aria-labelledby="past-title">
    <h2 id="past-title" class="label">{t('Demandes passées')}</h2>
    <ul>
      {#each shown as r (r.id)}
        {@const project = projectName(projects.list, r.project_id)}
        <li>
          <p class="where small faint">
            <time class="tnum" datetime={r.created_at}>{dayLabel(r.created_at)} · {time(r.created_at)}</time>
            {#if r.meeting_id}
              <a href={href(`/meetings/${r.meeting_id}?tab=requests&request=${r.id}`)}>{t('Ouvrir la réunion')}</a>
            {:else if project}
              <a href={href(`/projects/${r.project_id}`)}>{t('Projet {name}', { name: project })}</a>
            {/if}
          </p>
          <RequestCard req={r} compact showMeta={false} />
        </li>
      {/each}
    </ul>
    {#if more}
      <button class="btn ghost sm" onclick={loadMore} disabled={loadingMore}>{t('Afficher les demandes plus anciennes')}</button>
    {/if}
  </section>
{:else if list && !list.length && projectId}
  <p class="faint small">{t('Aucune demande pour ce projet.')}</p>
{:else if list && !list.length && !hidden}
  {@render empty()}
{/if}

<style>
  .label { margin-bottom: 8px; }
  ul { list-style: none; margin: 0 0 12px; padding: 0; display: flex; flex-direction: column; gap: 14px; }
  .where { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; margin-bottom: 4px; min-height: 24px; }
  .where a { display: inline-flex; align-items: center; min-height: 24px; color: var(--accent-text); }
</style>
