<script lang="ts">
  // The line « Notes du jour » of the « Notes » list (#1178) and, open, its notes under a heading
  // for each month. The rows are the list's own (`row`): same keys, ticking and right-click.
  import { tick, type Snippet } from 'svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { t, tn } from '../../lib/i18n.svelte';
  import { addDays, monthName, shortDayName } from '../../lib/dayNote.svelte';
  import type { MemoSummary } from '../../lib/types';

  let {
    open,
    total,
    latest,
    rows,
    more,
    current,
    today,
    row,
    ontoggle,
    onmore,
  }: {
    open: boolean;
    total: number;
    latest: string | null;
    rows: MemoSummary[];
    /** Older days are not shown yet. */
    more: boolean;
    /** The note open is one of them and the group is closed: the line says it holds it. */
    current: boolean;
    today: string;
    row: Snippet<[MemoSummary]>;
    ontoggle: (open: boolean) => void;
    onmore: () => Promise<void>;
  } = $props();

  const last = $derived.by(() => {
    if (!latest) return '';
    if (latest === today) return t('dernière aujourd’hui');
    if (latest === addDays(today, -1)) return t('dernière hier');
    return t('dernière le {date}', { date: shortDayName(latest, today) });
  });
  const months = $derived.by(() => {
    const out: { month: string; notes: MemoSummary[] }[] = [];
    for (const m of rows) {
      const month = m.day!.slice(0, 7);
      if (out.at(-1)?.month !== month) out.push({ month, notes: [] });
      out.at(-1)!.notes.push(m);
    }
    return out;
  });

  let box: HTMLElement | undefined = $state();
  /** « Voir les précédentes »: the focus goes on to the first day it brought. */
  async function previous() {
    const shown = rows.length;
    await onmore();
    await tick();
    if (document.activeElement === document.body || box?.contains(document.activeElement)) {
      box?.querySelectorAll<HTMLAnchorElement>('a.mitem')[shown]?.focus();
    }
  }
</script>

<div class="daygroup" bind:this={box} data-day-group>
  <button type="button" class="line" class:current aria-expanded={open} aria-current={current ? 'true' : undefined} onclick={() => ontoggle(!open)}>
    <span class="gicon"><Icon name="calendar" size={15} /></span>
    <span class="grow">
      <span class="title">{t('Notes du jour')}</span>
      <span class="sub">{tn(total, '{n} note', '{n} notes')} · {last}</span>
    </span>
    <span class="chev" class:open><Icon name="chevron" size={14} /></span>
  </button>
  {#if open && rows.length}
    <div class="kids">
      {#each months as g (g.month)}
        <h2 class="month">{monthName(`${g.month}-01`)}</h2>
        {#each g.notes as m (m.id)}{@render row(m)}{/each}
      {/each}
      {#if more}
        <button type="button" class="btn ghost sm" onclick={() => void previous()}>{t('Voir les précédentes')}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .line { display: flex; align-items: center; gap: 10px; width: 100%; padding: 9px 12px; margin: 2px 0 6px; border: 0; border-radius: 10px; background: var(--surface); box-shadow: inset 0 0 0 1px var(--line); color: inherit; font: inherit; text-align: left; position: relative; cursor: pointer; }
  .line:hover { background: var(--hover); }
  .line:focus-visible { outline-offset: -2px; }
  /* The mark of the note open, as on its row. */
  .line.current { box-shadow: 0 0 0 1px var(--accent-line), var(--shadow-md); }
  .line.current::before { content: ''; position: absolute; left: 0; top: 12px; bottom: 12px; width: 3px; border-radius: 0 3px 3px 0; background: var(--accent); }
  .gicon { color: var(--accent-text); display: inline-flex; }
  .title { display: block; font-weight: 600; font-size: 13.5px; letter-spacing: -0.005em; }
  .sub { display: block; font-size: var(--fs-meta); color: var(--text-3); }
  .chev { color: var(--text-3); display: inline-flex; }
  .chev.open { transform: rotate(90deg); }
  .kids { margin: 0 0 8px 12px; padding-left: 6px; border-left: 2px solid var(--line); }
  .month { margin: 0; padding: 4px 12px; font-size: var(--fs-micro); font-weight: 600; color: var(--text-3); text-transform: uppercase; letter-spacing: 0.02em; }
</style>
