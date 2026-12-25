<script lang="ts">
  // The bar above an opened note of the day (#1178): the previous and next days that have a note,
  // today's, and the previous days. Nothing shows above any other note. Moving creates nothing.
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { navigate } from '../../lib/router.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { addDays, dayName, useToday } from '../../lib/dayNote.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import type { DayNoteAround, MemoSummary, MemosChanged } from '../../lib/types';

  /** Days offered by « Jours précédents ». */
  const MENU_DAYS = 7;

  let {
    id,
    onnote,
    onall,
  }: {
    /** The note open. */
    id: number;
    /** The note open when it is a note of the day, `null` otherwise. */
    onnote: (memo: MemoSummary | null) => void;
    /** « Toutes les notes du jour ». */
    onall: () => void;
  } = $props();

  const today = useToday();
  let around = $state.raw<DayNoteAround | null>(null);
  /** Today's note and the days before today, latest first. */
  let days = $state.raw<MemoSummary[]>([]);
  const todayNote = $derived(days.find((m) => m.day === today.day));
  const earlier = $derived(days.filter((m) => m.day! < today.day).slice(0, MENU_DAYS));
  /** The notes the bar leads to: one of them opened shows the bar at once, without it going away. */
  const known = $derived(new Set([around?.memo.id, around?.previous, around?.next, ...days.map((m) => m.id)]));
  const shown = $derived(around && known.has(id) ? around : null);
  /** The neighbours are those of the note open, not yet of the one just left. */
  const ready = $derived(shown?.memo.id === id);

  let aroundSeq = 0;
  async function loadAround(note: number) {
    const my = ++aroundSeq;
    try {
      const got = await api.getDayNoteAround(note);
      if (my !== aroundSeq) return;
      const first = !around;
      around = got;
      onnote(got?.memo ?? null);
      if (got && first) void loadDays();
    } catch (e) {
      if (my === aroundSeq) toastError(e);
    }
  }
  let daysSeq = 0;
  async function loadDays() {
    const my = ++daysSeq;
    try {
      const page = await api.listDayNotes({}, addDays(today.day, 1), MENU_DAYS + 1);
      if (my === daysSeq) days = page.memos;
    } catch {
      // The menu keeps what it showed: the arrows do not depend on it.
    }
  }

  $effect(() => {
    const note = id;
    untrack(() => void loadAround(note));
  });
  $effect(() => {
    void today.day;
    untrack(() => {
      if (around) void loadDays();
    });
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  function refresh() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      void loadAround(id);
      if (around) void loadDays();
    }, 300);
  }
  function changed(ev: MemosChanged) {
    if (ev.id === null) return refresh();
    const gone = ev.change === 'deleted';
    if (around && ev.id === around.memo.id && ev.memo) {
      around = { ...around, memo: ev.memo };
      onnote(ev.memo);
    }
    // A day came or went: the arrows and the menu are read again. A line or a new name changes
    // neither.
    if (gone ? known.has(ev.id) : ev.memo?.day && !known.has(ev.id)) refresh();
  }
  onMount(() => {
    const off = onEvent('steno://memos', changed);
    return () => {
      off();
      clearTimeout(timer);
      onnote(null);
    };
  });

  const open = (note: number | null | undefined) => {
    if (ready && note != null) navigate(`/notes/${note}`);
  };
  const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const items = $derived<MenuItem[]>([
    ...earlier.map((m) => ({ key: String(m.id), label: capital(dayName(m.day!, today.day)), action: () => navigate(`/notes/${m.id}`) })),
    { key: 'all', label: t('Toutes les notes du jour'), separatorBefore: earlier.length > 0, action: onall },
  ]);
  const day = $derived(shown?.memo.day ?? '');
</script>

{#if shown}
  <nav class="daybar" aria-label={t('Note du jour et jours voisins')} data-day-bar>
    <!-- `aria-disabled`, not `disabled`: reaching the first day keeps the focus on the arrow. -->
    <button type="button" class="btn sm ghost icon back" aria-disabled={!ready || shown.previous === null} title={t('Jour précédent')} aria-label={t('Jour précédent')} onclick={() => open(shown.previous)}><Icon name="chevron" size={14} /></button>
    <button type="button" class="btn sm ghost icon" aria-disabled={!ready || shown.next === null} title={t('Jour suivant')} aria-label={t('Jour suivant')} onclick={() => open(shown.next)}><Icon name="chevron" size={14} /></button>
    <span class="where"><Icon name="calendar" size={14} /> <span class="ellipsis">{day === today.day ? t('Note du jour') : t('Note du {date}', { date: dayName(day, today.day) })}</span></span>
    <span class="grow"></span>
    {#if day !== today.day}
      <!-- Without a note today, the home screen: nothing is created by moving around. -->
      <button type="button" class="btn sm ghost" onclick={() => navigate(todayNote ? `/notes/${todayNote.id}` : '/today')}>{t('Aujourd’hui')}</button>
    {/if}
    <span class="days"><Menu label={t('Jours précédents')} icon="calendar" {items} title={t('Jours précédents')} /></span>
  </nav>
{/if}

<style>
  .daybar { container-type: inline-size; flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 4px; padding: 10px 16px 0; min-width: 0; white-space: nowrap; font-size: 12.5px; background: var(--surface); }
  .back :global(svg) { transform: rotate(180deg); }
  .btn[aria-disabled='true'] { opacity: 0.4; cursor: default; }
  .btn[aria-disabled='true']:hover { background: transparent; }
  .where { display: inline-flex; align-items: center; gap: 6px; margin-left: 6px; min-width: 0; font-weight: 600; color: var(--accent-text); }
  .days :global([aria-haspopup='menu'] > svg:last-child) { transform: rotate(90deg); }
  /* A narrow note: the day goes under the buttons, whole, and « Jours précédents » keeps its
     calendar and its chevron, named for screen readers. */
  @container (max-width: 440px) {
    .where { order: 1; flex-basis: 100%; }
    .days :global([aria-haspopup='menu']) { font-size: 0; gap: 4px; }
  }
</style>
