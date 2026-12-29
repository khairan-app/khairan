<script lang="ts">
  // « Aujourd’hui »: a note to write, the day in order of time with a « now » line, and the open
  // actions. On the first day, where to start.
  import { flushSync, onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { isOwnLine } from '../../lib/dayNote.svelte';
  import { isoDate } from '../../lib/format';
  import { overdueFirst } from '../../lib/group';
  import { i18n, locale, t } from '../../lib/i18n.svelte';
  import { applyMemoChange, memoExcerpt, memoListLabel } from '../../lib/memos';
  import { MemoReads } from '../../lib/memoReads';
  import { buildDay, sameLocalDay } from '../../lib/today';
  import type { Action, DayNote, Meeting, MeetingSummary, MemosChanged, MemoSummary, UpcomingEvent } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { onActions, ticked } from '../actionChanges';
  import { readClock, thisMoment, today } from '../clock.svelte';
  import ActionLine from '../components/ActionLine.svelte';
  import DayLineSheet from '../components/DayLineSheet.svelte';
  import DayNoteCard from '../components/DayNoteCard.svelte';
  import HeldCard from '../components/HeldCard.svelte';
  import FirstSteps from '../components/FirstSteps.svelte';
  import Ico from '../components/Ico.svelte';
  import ListeningCards from '../components/ListeningCards.svelte';
  import PlanLine from '../components/PlanLine.svelte';
  import { line } from '../gestures';
  import { meetingTitle } from '../meetingActions';
  import { isBeside, nav, push, restart, switchTab } from '../nav.svelte';
  import { openNotePage, writeNote } from '../noteActions';
  import { duration, time, tn } from '../numbers';
  import { calendarRead } from '../phoneCalendar.svelte';
  import { layout } from '../room.svelte';
  import { sheets } from '../sheets.svelte';
  import { sync } from '../sync.svelte';
  import { isAlone, syncLine, waitingWords } from '../syncWords';
  import { onWrist, watch } from '../watch.svelte';

  /** Actions shown before « Tout voir ». */
  const ACTIONS = 5;
  const DAY_MEMOS = 200;

  const now = $derived(thisMoment());
  let meetings = $state.raw<MeetingSummary[]>([]);
  let planned = $state.raw<Meeting[]>([]);
  let events = $state.raw<UpcomingEvent[]>([]);
  let memos = $state.raw<MemoSummary[]>([]);
  let actions = $state.raw<Action[]>([]);
  /** `null`: not read yet. */
  let anything = $state<boolean | null>(null);
  /** That no computer is linked is news on the first day only: a phone may well be used alone. */
  const said = $derived(isAlone(sync.status) && anything !== false ? null : syncLine(sync.status, sync.looking));
  let loaded = $state(false);

  let dayNote = $state.raw<DayNote | null>(null);
  /** Asked for at least once: until then, the day could say its note a second time. */
  let dayNoteRead = $state(false);
  /** The sheet that adds a line to it. */
  let adding = $state(false);
  /** What a screen reader hears once a line is in it. */
  let heard = $state('');
  // The note of the day is said once, in its card.
  const day = $derived(buildDay({ now, meetings, planned, events, memos: memos.filter((m) => m.id !== dayNote?.id) }));
  const date = $derived.by(() => {
    const d = new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long' }).format(now);
    return d.charAt(0).toUpperCase() + d.slice(1);
  });

  let seq = 0;
  async function loadMeetings() {
    const my = ++seq;
    const now = readClock();
    const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    const [held, coming, open] = await Promise.allSettled([api.listMeetings({ from: isoDate(yesterday), planned: false }), api.upcoming(1), api.listActions({ status: 'open' })]);
    if (my !== seq) return;
    if (held.status === 'fulfilled') meetings = held.value;
    if (coming.status === 'fulfilled') ({ planned, events } = coming.value);
    if (open.status === 'fulfilled') actions = overdueFirst(open.value).slice(0, ACTIONS);
    const failed = [held, coming, open].find((r) => r.status === 'rejected');
    if (failed && !loaded) toastError(failed.reason);
  }

  const reads = new MemoReads();
  let memoSeq = 0;
  async function loadMemos() {
    const my = ++memoSeq;
    const now = readClock();
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const page = await reads.read(api.listMemoSummaries({ createdFrom: midnight.toISOString(), limit: DAY_MEMOS }), { keep: (m) => sameLocalDay(m.created_at, now), limit: DAY_MEMOS });
    if (my === memoSeq) memos = page.memos;
  }
  /** Whether Khairan holds anything at all, today or not. */
  async function look() {
    const [m, n] = await Promise.all([api.listMeetings({ limit: 1 }), api.listMemoSummaries({ limit: 1 })]);
    anything = m.length > 0 || n.memos.length > 0 || (n.pinned?.length ?? 0) > 0;
  }
  let dayNoteSeq = 0;
  let dayNoteSoon: ReturnType<typeof setTimeout> | undefined;
  /** What the card shows. A failed read keeps what it showed. */
  async function loadDayNote() {
    clearTimeout(dayNoteSoon);
    const my = ++dayNoteSeq;
    try {
      const note = await api.getDayNote();
      if (my === dayNoteSeq) dayNote = note;
    } catch {
      // Nothing to say: the day tells its own failures.
    }
    dayNoteRead = true;
  }
  /** Reads the card again only for what can change it, as on the computer. */
  function dayNoteChanged(ev: MemosChanged) {
    if (isOwnLine(ev.write_id)) return;
    const shown = dayNote;
    const isShown = shown !== null && ev.id === shown.id;
    const appeared = shown === null && ev.memo !== null && sameLocalDay(ev.memo.created_at, readClock()) && !memos.some((m) => m.id === ev.id);
    if (ev.id !== null && !isShown && !appeared) return;
    // Its text leaves the screen at once, before the core is asked again.
    if (isShown && ev.change === 'deleted') dayNote = null;
    else if (isShown && ev.memo?.confidential) dayNote = { ...shown, confidential: true, lines: [], line_count: 0 };
    dayNoteSeq++;
    clearTimeout(dayNoteSoon);
    dayNoteSoon = setTimeout(() => void loadDayNote(), 300);
  }
  /** The card comes with the answer: the event of one's own line is not read back. */
  function added(note: DayNote) {
    dayNoteSeq++;
    dayNote = note;
    anything = true;
    heard = t('Ligne ajoutée à la note du jour.');
  }
  /** At once, while the finger's touch still lets the keyboard come. */
  const addLine = () => {
    heard = '';
    flushSync(() => (adding = true));
  };

  async function load() {
    try {
      await Promise.all([loadMeetings(), loadMemos(), loadDayNote(), look()]);
    } catch (e) {
      if (!loaded) toastError(e);
    }
    loaded = true;
  }

  let soon: ReturnType<typeof setTimeout> | undefined;
  function memosChanged(ev: MemosChanged) {
    reads.saw(ev);
    dayNoteChanged(ev);
    // A note just written is behind us, not after the « now » line until its next move.
    const now = readClock();
    const next = applyMemoChange(memos, ev, { keep: (m) => sameLocalDay(m.created_at, now), complete: memos.length < DAY_MEMOS });
    if (next) memos = next;
    if (next && ev.change !== 'deleted' && ev.memo) {
      anything = true;
      return;
    }
    clearTimeout(soon);
    soon = setTimeout(() => void load(), 300);
  }

  onMount(() => {
    void load();
    const shown = () => document.visibilityState === 'visible' && void load();
    document.addEventListener('visibilitychange', shown);
    const offs = [
      onEvent('steno://meetings', () => void load()),
      onEvent('steno://report', () => void loadMeetings()),
      onEvent('steno://memos', memosChanged),
      onActions((id, how) => {
        const next = ticked(actions, id, how);
        if (next) actions = next;
        else void loadMeetings();
      }),
    ];
    return () => {
      for (const off of offs) off();
      clearTimeout(soon);
      clearTimeout(dayNoteSoon);
      document.removeEventListener('visibilitychange', shown);
    };
  });
  // Another day: read again.
  let read = today();
  $effect(() => {
    if (today() === read) return;
    read = today();
    dayNote = null; // yesterday's: today's, if there is one, comes with the load
    untrack(() => void load());
  });
  // The calendar arrives after the core has started: its events are read again then.
  $effect(() => {
    if (calendarRead.at) untrack(() => void loadMeetings());
  });

  async function allActions() {
    if (!nav.two) restart('actions');
    await switchTab('actions');
  }
</script>

<div class="pg-top">
  <span class="date">{date}</span>
  <div class="rbs">
    <button type="button" class="rb tap" aria-label={t('Rechercher')} onclick={() => push({ kind: 'search' })}><Ico name="search" size={21} stroke={1.8} /></button>
    {#if !layout.settings}<button type="button" class="rb tap" data-go="settings" aria-label={t('Réglages')} onclick={() => push({ kind: 'settings' })}><Ico name="settings" size={21} stroke={1.8} /></button>{/if}
  </div>
</div>
<h1 class="t1">{t('Aujourd’hui')}</h1>
{#if said}<button type="button" class="sync-line tap" onclick={() => push({ kind: 'sync' })}><i class="led" class:on={said.on}></i><span>{said.text}</span></button>{:else if !sync.status}<p class="sync-line">&nbsp;</p>{/if}
{#if sync.status?.held}<HeldCard status={sync.status} />{/if}
{#if sync.away}
  {@const w = waitingWords(sync.waiting)}
  <div class="inf"><Ico name="up" size={20} stroke={1.9} /><p>{w.before}{#if w.what}<b>{w.what}</b>{/if}{w.after}</p></div>
{/if}
<ListeningCards />
<button type="button" class="srch big" onclick={() => writeNote()}>{t('Écrire une note…')}</button>

{#if loaded && dayNoteRead}
  {#if anything === false}
    <FirstSteps day={day.items.length > 0 || day.allDay.length > 0} />
  {/if}
  <div class="parts">
  {#if day.items.length || day.allDay.length || anything !== false}
    <section>
    {#if anything !== false}<DayNoteCard note={dayNote} onadd={addLine} />{/if}
    <h2 class="st">{t('La journée')}</h2>
    <div class="day">
      {#each day.allDay as e (e.id)}
        <PlanLine event={e} allDay />
      {/each}
      {#each day.items as item, i (`${item.kind} ${item.kind === 'meeting' || item.kind === 'planned' ? item.meeting.id : item.kind === 'event' ? item.event.id : item.memo.id}`)}
        {#if i === day.nowIndex}{@render nowLine()}{/if}
        {#if item.kind === 'meeting'}
          {@const m = item.meeting}
          {@const waits = watch.waits(m.id)}
          <div class="ev">
            <button type="button" class="main" use:line={{ onHold: () => (sheets.meeting = m) }} aria-current={isBeside('meeting', m.id)} onclick={() => push({ kind: 'meeting', id: m.id })}>
              <time datetime={item.at}>{time(item.at)}</time>
              <span>
                <b>{meetingTitle(m)}</b>
                <small>
                  {#if waits}<span class="cp acc"><Ico name="watch" size={14} stroke={1.8} /><span>{onWrist(waits)}</span></span>{:else if m.ended_at}<span>{duration(m.started_at, m.ended_at)}</span>{/if}
                  {#if m.confidential}<span class="cp"><Ico name="lock" size={14} stroke={1.8} />{t('Confidentielle')}</span>{/if}
                  {#if m.open_actions}<span class="cp acc"><Ico name="actions" size={14} stroke={1.8} />{tn(m.open_actions, '{n} action', '{n} actions')}</span>{/if}
                </small>
              </span>
            </button>
            {#if sync.isUnsent('meetings', m.id)}{@render unsent()}{/if}
          </div>
        {:else if item.kind === 'memo'}
          {@const n = item.memo}
          {@const excerpt = memoExcerpt(n)}
          <div class="ev mine">
            <button type="button" class="main" use:line={{ onHold: () => (sheets.note = n) }} aria-current={isBeside('note', n.id)} onclick={() => openNotePage(n.id)}>
              <time datetime={item.at}>{time(item.at)}</time>
              <span><b>{memoListLabel(n, i18n.lang)}</b>{#if n.confidential}<small><Ico name="lock" size={15} />{t('Confidentielle')}</small>{:else if excerpt}<small><span>{excerpt}</span></small>{/if}</span>
            </button>
            {#if sync.isUnsent('notes', n.id)}{@render unsent()}{/if}
          </div>
        {:else if item.kind === 'planned'}
          <PlanLine meeting={item.meeting} />
        {:else}
          <PlanLine event={item.event} />
        {/if}
      {/each}
      {#if day.nowIndex === day.items.length}{@render nowLine()}{/if}
    </div>
    </section>
  {/if}
  {#if actions.length}
    <section class="open">
    <div class="st"><h2>{t('Actions ouvertes')}</h2><button type="button" class="tap" onclick={() => void allActions()}>{t('Tout voir')}</button></div>
    <div class="cd">{#each actions as a (a.id)}<ActionLine action={a} />{/each}</div>
    </section>
  {/if}
  </div>
{/if}

<p class="sr-only" aria-live="polite">{heard}</p>
{#if adding}<DayLineSheet onadded={added} onclose={() => (adding = false)} />{/if}

{#snippet nowLine()}
  <div class="now">{t('maintenant · {time}', { time: time(now.toISOString()) })}</div>
{/snippet}

{#snippet unsent()}
  <span class="unsent"><Ico name="up" size={20} stroke={1.9} /><span class="sr-only">{t('Pas encore sur l’ordinateur')}</span></span>
{/snippet}

<style>
  /* With room for two pages: the day, and next to it what is left to do, both seen at once. */
  :global(.two:not(.table) [data-place='alone']) > .parts { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); align-items: start; }
  /* On a table: the day above the fold; the note to write and the actions below. */
  :global(.table [data-place='alone']) > .srch.big, :global(.table [data-place='alone']) .open { position: fixed; left: var(--rail-l); right: var(--rail-r); }
  :global(.table [data-place='alone']) > .srch.big { top: var(--fold-bottom); width: auto; margin-right: var(--side); }
  :global(.table [data-place='alone']) .open { top: calc(var(--fold-bottom) + max(54px, 3.4rem) + 18px); bottom: 0; overflow: hidden auto; padding-bottom: calc(var(--safe-b) + var(--above-tabs) + 16px); }
  :global(.table [data-place='alone']) .open > .st { margin-top: 13px !important; }
  .inf b { font-weight: 600; }
  .unsent { padding-right: 15px; color: var(--text-3); }
</style>
