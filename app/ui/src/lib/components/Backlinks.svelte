<script lang="ts" module>
  /** Each list's own id, for `aria-controls`. */
  let lists = 0;
</script>

<script lang="ts">
  // « Cité dans » (#1094): the notes that cite this note, meeting, person, project or extract, most
  // recently changed first, paged. Shown only when some note cites it. Read again (debounced) only
  // when the citing notes may have changed: a deletion, several notes at once, a write that changed
  // what a note cites (`links_changed`), a listed note's confidentiality; for a person, a merge or a
  // separation (`steno://meetings`). An autosave that keeps a note's references never reads it again.
  import { untrack } from 'svelte';
  import { api, onEvent } from '../api';
  import type { Backlink, LinkKind, MemoCursor } from '../types';
  import { href } from '../router.svelte';
  import { relDay } from '../format';
  import { i18n, t, tn } from '../i18n.svelte';
  import {
    BACKLINKS_PAGE, BACKLINKS_PAGE_MAX, BACKLINKS_RELOAD_MS, backlinksCollapsed, backlinksEffect, patchBacklinks, setBacklinksCollapsed,
  } from '../backlinks';
  import Icon from './Icon.svelte';

  let {
    kind,
    target,
    compact = false,
    level = 2,
  }: {
    kind: LinkKind;
    target: string;
    /** On an extract's card: a small count that unfolds the list, folded at first and not remembered. */
    compact?: boolean;
    /** The level of the section's heading in its page. */
    level?: 2 | 3;
  } = $props();

  const listId = `backlinks-${++lists}`;
  let items = $state<Backlink[]>([]);
  let next = $state<MemoCursor | null>(null);
  let total = $state(0);
  let open = $state(untrack(() => !compact && !backlinksCollapsed(kind)));
  let loadingMore = $state(false);
  /** Only the latest read is applied: a slow one never overwrites a newer one. */
  let reads = 0;

  /** Reads the first page again, as long as what is shown (folded and compact: just the count). */
  async function load() {
    const read = ++reads;
    const limit = compact && !open ? 1 : Math.min(Math.max(items.length, BACKLINKS_PAGE), BACKLINKS_PAGE_MAX);
    try {
      const page = await api.listBacklinks({ kind, target, limit });
      // An answer that is not a page leaves the list as it is.
      if (read !== reads || !Array.isArray(page?.backlinks)) return;
      items = page.backlinks;
      next = page.next;
      total = page.total;
    } catch {
      // Kept as it was: the next change reads it again.
    }
  }

  async function more() {
    if (!next || loadingMore) return;
    loadingMore = true;
    const read = reads;
    try {
      const page = await api.listBacklinks({ kind, target, limit: BACKLINKS_PAGE, cursor: next });
      if (read !== reads || !Array.isArray(page?.backlinks)) return;
      const shown = new Set(items.map((b) => b.memo_id));
      items = [...items, ...page.backlinks.filter((b) => !shown.has(b.memo_id))];
      next = page.next;
      total = page.total;
    } catch {
      // The button stays: the user may try again.
    } finally {
      loadingMore = false;
    }
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  function reload() {
    clearTimeout(timer);
    timer = setTimeout(() => void load(), BACKLINKS_RELOAD_MS);
  }

  // Another target (the page shows another note, meeting…): its list from the start.
  $effect(() => {
    void kind;
    void target;
    untrack(() => {
      items = [];
      next = null;
      total = 0;
      void load();
    });
  });

  $effect(() => {
    // A linked folder names its files at the pass that follows a change of title or folder: what
    // the `[[Name]]` of its notes mean changes then, not at the event of the note (#1276).
    let renamed = false;
    // What named each note's file at its last event: a save may change the title with the text.
    const places = new Map<number, string>();
    const offs = [
      onEvent('steno://memos', (e) => {
        if (e.id !== null && e.memo) {
          const place = JSON.stringify([e.memo.title, e.memo.project_id, e.memo.folder_id ?? null]);
          if (places.get(e.id) !== place) renamed = true;
          places.set(e.id, place);
        }
        const effect = backlinksEffect(e, items);
        if (effect === 'reload') reload();
        else if (effect === 'patch') items = patchBacklinks(items, e, i18n.lang);
      }),
    ];
    if (kind === 'note')
      offs.push(
        onEvent('steno://memo-sync', () => {
          if (renamed) reload();
          renamed = false;
        }),
      );
    // A merge or a separation changes whose citations a person page gathers.
    if (kind === 'person') offs.push(onEvent('steno://meetings', reload));
    return () => {
      clearTimeout(timer);
      offs.forEach((off) => off());
    };
  });

  function toggle() {
    open = !open;
    if (compact) {
      if (open && items.length < Math.min(total, BACKLINKS_PAGE)) void load();
    } else setBacklinksCollapsed(kind, !open);
  }
</script>

{#if total > 0}
  <section class="backlinks" class:compact aria-label={compact ? undefined : t('Cité dans')} data-backlinks={kind}>
    {#if compact}
      <button
        type="button"
        class="count-btn"
        aria-expanded={open}
        aria-controls={listId}
        title={tn(total, 'Cité dans {n} note', 'Cité dans {n} notes')}
        onclick={toggle}
      ><Icon name="link2" size={12} />{tn(total, 'Cité dans {n} note', 'Cité dans {n} notes')}</button>
    {:else}
      <svelte:element this={`h${level}`} class="head">
        <button type="button" class="tgl" aria-expanded={open} aria-controls={listId} onclick={toggle}>
          <span class="chev" class:open aria-hidden="true"><Icon name="chevron" size={13} /></span>
          {t('Cité dans')}<span class="count tnum">{total}</span>
        </button>
      </svelte:element>
    {/if}
    {#if open}
      <ul class="list" id={listId}>
        {#each items as b (b.memo_id)}
          <li>
            <a class="entry" href={href(`/notes/${b.memo_id}`)}>
              <span class="line">
                <span class="title ellipsis">{b.title}</span>
                {#if b.confidential}<span class="lock" title={t('Confidentielle')}><Icon name="lock" size={12} /></span>{/if}
                <span class="when tnum">{relDay(b.updated_at)}</span>
              </span>
              {#if b.snippet}<span class="snippet">{b.snippet}</span>{/if}
            </a>
          </li>
        {/each}
      </ul>
      {#if next}
        <button type="button" class="btn ghost sm more" onclick={() => void more()} disabled={loadingMore}>{t('Afficher plus')}</button>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .backlinks { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .head { margin: 0; font-size: var(--fs-meta); font-weight: 600; }
  .tgl { display: inline-flex; align-items: center; gap: 6px; border: 0; background: transparent; color: var(--text-2); font: inherit; padding: 4px 6px; margin-left: -6px; border-radius: 6px; cursor: pointer; }
  .tgl:hover { background: var(--hover); color: var(--text); }
  .chev { display: inline-flex; transition: transform 0.12s ease; }
  .chev.open { transform: rotate(90deg); }
  .count { color: var(--text-3); font-weight: 500; }
  .count-btn { align-self: flex-start; display: inline-flex; align-items: center; gap: 4px; border: 0; background: var(--surface-2); color: var(--text-2); font: inherit; font-size: var(--fs-meta); padding: 1px 8px; border-radius: var(--r-pill); cursor: pointer; }
  .count-btn:hover, .count-btn[aria-expanded='true'] { background: var(--accent-soft); color: var(--accent-text); }
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .entry { display: flex; flex-direction: column; gap: 2px; padding: 6px 8px; border-radius: 8px; text-decoration: none; color: inherit; min-width: 0; }
  .entry:hover { background: var(--hover); }
  .entry:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  .line { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .title { flex: 1; min-width: 0; font-weight: 550; }
  .lock { color: var(--text-3); display: inline-flex; }
  .when { color: var(--text-3); font-size: var(--fs-meta); }
  .snippet { color: var(--text-2); font-size: var(--fs-meta); overflow-wrap: anywhere; }
  .more { align-self: flex-start; }
</style>
