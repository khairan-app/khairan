<script lang="ts">
  // The home screen (« Aujourd’hui »): a capture field that fills the note of the day or writes a new
  // note (#1178), the note of the day's last lines, the day's meetings and notes in time order
  // with a « now » line, the recent meetings left without a summary (#1292), and a rail with the open actions and the recent notes. Nothing starts on
  // its own, and it never asks for the calendar permission by itself (on the first day, the start
  // card offers it: #1317).
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import { actionChange, onActionUndone } from '../lib/actionUndo';
  import { href, navigate, router } from '../lib/router.svelte';
  import { EXAMPLE_PATH } from '../lib/example/id';
  import type { Action, DayNote, MeetingSummary, MemoSummary, MemosChanged, Meeting, UpcomingEvent, ProjectBrief } from '../lib/types';
  import { buildDay, msUntilMidnight, sameLocalDay, type DayItem } from '../lib/today';
  import { isOverdue, overdueFirst } from '../lib/group';
  import { applyMemoChange, memoExcerpt, memoListLabel } from '../lib/memos';
  import { MemoReads } from '../lib/memoReads';
  import { duration, fullDate, isoDate, relDay, shortDate, time, wideClock } from '../lib/format';
  import { ownerName } from '../lib/components/speakers';
  import { refocusList, toastError } from '../lib/ui.svelte';
  import { live } from '../lib/live.svelte';
  import { clearHomeDraft, discardHomeDraft, homeDraft, homeDraftTyped } from '../lib/homeDraft.svelte';
  import { composing } from '../lib/composition';
  import DueDate from '../lib/components/DueDate.svelte';
  import FirstDay from '../lib/components/FirstDay.svelte';
  import SummaryMissing from '../lib/components/SummaryMissing.svelte';
  import { firstDayHidden, hideFirstDay } from '../lib/firstDay';
  import Icon from '../lib/components/Icon.svelte';
  import OldAppNotice from '../lib/components/OldAppNotice.svelte';
  import { i18n, locale, t, tn } from '../lib/i18n.svelte';
  import { roving } from '../lib/roving';
  import DayNoteCard from '../lib/components/DayNoteCard.svelte';
  import { isOwnLine, saveCaptureChoice, savedCaptureChoice, sendDayLine, type CaptureChoice } from '../lib/dayNote.svelte';

  const RAIL_ITEMS = 5;
  /** The day's notes asked for at most: below it, the day's list holds every note created today. */
  const DAY_MEMOS = 200;

  let now = $state(new Date());
  let meetings = $state<MeetingSummary[]>([]);
  let planned = $state<Meeting[]>([]);
  /** The planned meetings that have notes (#1173). */
  let withNotes = $state.raw<Set<string>>(new Set());
  let events = $state<UpcomingEvent[]>([]);
  // Summaries (no body), replaced whole, never mutated.
  let dayMemos = $state.raw<MemoSummary[]>([]);
  let recent = $state.raw<MemoSummary[]>([]);
  let openActions = $state<Action[]>([]);
  let calendar = $state<string | undefined>();
  /** Whether Khairan holds any meeting at all, planned and old ones included (`null`: not read). */
  let anyMeeting = $state<boolean | null>(null);
  let captureEl: HTMLInputElement | undefined = $state();

  const nowLabel = $derived(t('maintenant · {time}', { time: time(now.toISOString()) }));
  // --- The note of the day (#1178) ---
  let choice = $state<CaptureChoice>(savedCaptureChoice());
  let dayNote = $state.raw<DayNote | null>(null);
  /** The card was asked for at least once: until then, a list could show its note a second time. */
  let dayNoteRead = $state(false);
  /** A day before today has a note: the link under the card leads to them. */
  let previousDays = $state(false);
  /** The note of the day shows once, in its card. */
  const others = (list: MemoSummary[]) => list.filter((m) => m.id !== dayNote?.id);
  const recentShown = $derived(others(recent).slice(0, RAIL_ITEMS));
  const day = $derived(buildDay({ now, meetings, planned, events, memos: others(dayMemos) }));
  function itemKey(i: DayItem): string {
    return i.kind === 'event' ? `e-${i.event.id}` : i.kind === 'memo' ? `n-${i.memo.id}` : `${i.kind}-${i.meeting.id}`;
  }

  // --- The recall before the next meeting (#1722) ---
  /** The first meeting still to come: the only one the brief is asked for. */
  const nextMeeting = $derived(
    day.items.find((i) => (i.kind === 'planned' || i.kind === 'event') && Date.parse(i.at) > now.getTime()),
  );
  const nextKey = $derived(nextMeeting ? itemKey(nextMeeting) : null);
  /** Counts the loads of the meetings: what there is to recall changes with them. */
  let meetingsRead = $state(0);
  let recall = $state.raw<{ key: string; brief: ProjectBrief } | null>(null);
  $effect(() => {
    const key = nextKey;
    if (!key || !meetingsRead) return;
    const of = untrack(() =>
      nextMeeting?.kind === 'planned' ? { meetingId: nextMeeting.meeting.id } : nextMeeting?.kind === 'event' ? { eventId: nextMeeting.event.id } : null,
    );
    if (!of) return;
    let replaced = false;
    api.meetingBrief(of).then(
      (brief) => {
        if (!replaced) recall = brief ? { key, brief } : null;
      },
      () => {
        // Only a reminder: the day says nothing rather than something old.
        if (!replaced) recall = null;
      },
    );
    return () => (replaced = true);
  });
  function recallLine({ actions, decisions, questions }: ProjectBrief): string {
    const parts = [];
    if (actions.length) parts.push(tn(actions.length, '{n} action ouverte', '{n} actions ouvertes'));
    if (decisions.length) parts.push(tn(decisions.length, '{n} décision la dernière fois', '{n} décisions la dernière fois'));
    return parts.join(', ') || (questions.trim() ? t('Questions restées ouvertes') : '');
  }
  const recallOf = (i: DayItem) => (recall && recall.key === nextKey && itemKey(i) === nextKey ? recallLine(recall.brief) : '');

  const longDay = $derived(new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long' }).format(now));

  // A newer load replaces an older one still in flight (meetings and notes each have their own).
  // Each source keeps what it last loaded when another fails; the timeline only claims the day is
  // empty once its own sources have loaded (`null`: not loaded yet).
  let meetingsSeq = 0;
  let memosSeq = 0;
  let meetingsOk = $state<boolean | null>(null);
  let memosOk = $state<boolean | null>(null);
  const timelineFailed = $derived(meetingsOk === false || memosOk === false);
  const loaded = $derived(meetingsOk === true && memosOk === true && dayNoteRead);
  /** The rail's own read of the notes: their latest ones, whatever their date. */
  let recentOk = $state(false);

  // --- The first day (#1317) ---
  let startHidden = $state(firstDayHidden());
  const firstDay = $derived(!startHidden && loaded && recentOk && anyMeeting === false && !recent.length && !dayMemos.length && !dayNote);
  // The example meeting has this screen's address, one level down: no list beside it, and never
  // among the meetings. Back from it, the focus returns to its button on the start card.
  const example = $derived(router.route.path === EXAMPLE_PATH);
  let card: FirstDay | undefined = $state();
  let leftExample = false;
  $effect(() => {
    if (example) leftExample = true;
    else if (leftExample && card) {
      leftExample = false;
      void tick().then(() => card?.focusExample());
    }
  });
  function hideStart() {
    hideFirstDay();
    startHidden = true;
    captureEl?.focus();
  }

  // The rail waits for both reads, so that one section never pushes the other down as they land.
  // With nothing to put in it then, the day takes the whole width for this visit: what appears
  // later goes below the day rather than narrowing it under the pointer.
  let layout = $state<'rail' | 'wide' | null>(null);
  $effect(() => {
    if (layout === null && meetingsOk !== null && memosOk !== null && dayNoteRead) {
      layout = untrack(() => (openActions.length || recentShown.length ? 'rail' : 'wide'));
    }
  });
  let toasted = false;

  /** Everything: on opening, on focus and at midnight. */
  async function load() {
    await Promise.all([loadMeetings(), loadMemos(), loadDayNote(), loadPreviousDays()]);
  }

  /** The meetings, the calendar and the open actions: what meetings and reports change. */
  async function loadMeetings() {
    const my = ++meetingsSeq;
    now = new Date();
    // The day shows today's (one started yesterday may cross midnight); « Sans compte rendu » the week's.
    const week = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 7);
    const [m, up, actions, any] = await Promise.allSettled([
      api.listMeetings({ from: isoDate(week), planned: false }),
      api.upcoming(1),
      api.listActions({ status: 'open' }),
      startHidden ? Promise.resolve([]) : api.listMeetings({ limit: 1 }),
    ]);
    if (my !== meetingsSeq) return;
    if (m.status === 'fulfilled') meetings = m.value;
    if (up.status === 'fulfilled') {
      planned = up.value.planned;
      withNotes = new Set(up.value.with_notes);
      events = up.value.events;
      calendar = up.value.calendar;
    }
    if (actions.status === 'fulfilled') openActions = overdueFirst(actions.value).slice(0, RAIL_ITEMS);
    meetingsOk = m.status === 'fulfilled' && up.status === 'fulfilled';
    meetingsRead++;
    anyMeeting = any.status === 'fulfilled' ? any.value.length > 0 : null;
    // The timeline says by itself (alert) that its sources failed: only the actions rail toasts.
    const failure = actions.status === 'rejected' ? actions.reason : undefined;
    if (!failure) toasted = false;
    else if (!toasted) {
      toasted = true; // once, until a load succeeds: focus and event reloads do not repeat it
      toastError(failure);
    }
  }

  let dayNoteSeq = 0;
  let dayNoteTimer: ReturnType<typeof setTimeout> | undefined;
  /** What the card shows. A failed read keeps what it showed: the day does not depend on it. */
  async function loadDayNote() {
    clearTimeout(dayNoteTimer);
    const my = ++dayNoteSeq;
    try {
      const note = await api.getDayNote();
      if (my === dayNoteSeq) dayNote = note;
    } catch {
      // Nothing to say: the lists and the timeline tell their own failures.
    }
    dayNoteRead = true;
  }
  /** Reads the card again only for what can change it: its note, several notes at once, or a note
   * new to today while there is no card (another client may have just created it). */
  function dayNoteChanged(ev: MemosChanged) {
    if (isOwnLine(ev.write_id)) return;
    const shown = dayNote;
    const isShown = shown !== null && ev.id === shown.id;
    const appeared =
      shown === null && ev.memo !== null && sameLocalDay(ev.memo.created_at, now) && !dayMemos.some((m) => m.id === ev.id);
    if (ev.id !== null && !isShown && !appeared) return;
    // Its text leaves the screen at once, before the core is asked again.
    if (isShown && ev.change === 'deleted') dayNote = null;
    else if (isShown && ev.memo?.confidential) dayNote = { ...shown, confidential: true, lines: [], line_count: 0 };
    dayNoteSeq++;
    clearTimeout(dayNoteTimer);
    dayNoteTimer = setTimeout(() => void loadDayNote(), RELOAD_DELAY_MS);
  }

  let daysSeq = 0;
  let daysTimer: ReturnType<typeof setTimeout> | undefined;
  async function loadPreviousDays() {
    clearTimeout(daysTimer);
    const my = ++daysSeq;
    try {
      // As the « Notes » list groups them: a pinned one is with the pinned notes.
      const page = await api.listDayNotes({ pinsFirst: true }, isoDate(new Date()), 1);
      if (my === daysSeq) previousDays = page.memos.length > 0;
    } catch {
      // The link keeps what it showed.
    }
  }

  /** The notes changed while the day or the rail is being read: a late read never undoes them. */
  const reads = new MemoReads();
  /** The notes created today (local day), and apart the most recently changed for the rail. */
  async function loadMemos() {
    clearTimeout(memosTimer);
    const my = ++memosSeq;
    now = new Date();
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    // Each list is shown as soon as its own read lands, never once both have: `reads` merges the
    // notes changed while a read is in flight, and `memosChanged` patches the lists shown, so a
    // change between the two answers would otherwise reach neither the first list (already merged)
    // nor its rows (replaced by that list when the second answer lands), and the day could keep a
    // note's text after it was made confidential.
    const [memos, latest] = await Promise.allSettled([
      reads.read(api.listMemoSummaries({ createdFrom: midnight.toISOString(), limit: DAY_MEMOS }), { keep: (m) => sameLocalDay(m.created_at, now), limit: DAY_MEMOS }).then((p) => {
        if (my === memosSeq) dayMemos = p.memos;
      }),
      // On purpose, the rail fails silently: it keeps what it last showed, and the timeline does not depend on it.
      // One more than shown: the note of the day is left out of the rail.
      reads.read(api.listMemoSummaries({ limit: RAIL_ITEMS + 1 }), { limit: RAIL_ITEMS + 1 }).then((p) => {
        if (my === memosSeq) recent = p.memos;
      }),
    ]);
    if (my !== memosSeq) return;
    memosOk = memos.status === 'fulfilled';
    recentOk = latest.status === 'fulfilled';
  }

  // Several notes changed at once come in bursts (a project made confidential, an import): one reload.
  const RELOAD_DELAY_MS = 300;
  let memosTimer: ReturnType<typeof setTimeout> | undefined;
  /** One note changed: its row is patched in the day and in the rail, without asking the core. */
  function memosChanged(ev: MemosChanged) {
    reads.saw(ev);
    dayNoteChanged(ev);
    // A save of a text moves no day in or out of the previous ones.
    if (ev.change !== 'body' || ev.id === null) {
      clearTimeout(daysTimer);
      daysTimer = setTimeout(() => void loadPreviousDays(), RELOAD_DELAY_MS);
    }
    const inDay = applyMemoChange(dayMemos, ev, { keep: (m) => sameLocalDay(m.created_at, now), complete: dayMemos.length < DAY_MEMOS });
    // The rail never pages: shorter than its cap, it holds every note.
    const inRail = applyMemoChange(recent, ev, { limit: RAIL_ITEMS + 1, complete: recent.length < RAIL_ITEMS + 1 });
    if (!inDay || !inRail) {
      clearTimeout(memosTimer);
      memosTimer = setTimeout(() => void loadMemos(), RELOAD_DELAY_MS);
      return;
    }
    dayMemos = inDay;
    recent = inRail;
  }

  // While listening, `steno://live` comes every 250 ms with audio levels: reload only when the
  // live state, the live meeting or its confidentiality changes (what the day shows depends on them).
  let liveKey: string | undefined;
  $effect(() => {
    const key = `${live.s.state}|${live.s.meeting?.id ?? ''}|${live.s.meeting?.confidential ?? false}`;
    const changed = liveKey !== undefined && key !== liveKey;
    liveKey = key;
    if (changed) untrack(() => void loadMeetings());
  });
  let ticker: ReturnType<typeof setInterval> | undefined;
  let midnight: ReturnType<typeof setTimeout> | undefined;
  function armMidnight() {
    clearTimeout(midnight);
    midnight = setTimeout(() => {
      dayNote = null; // yesterday's: today's, if there is one, comes with the load
      void load();
      armMidnight();
    }, msUntilMidnight(new Date()) + 50);
  }
  onMount(() => {
    void load();
    const offs = [
      onEvent('steno://meetings', () => void loadMeetings()),
      onEvent('steno://report', () => void loadMeetings()),
      onEvent('steno://memos', memosChanged),
      onActionUndone(async (id) => {
        await loadMeetings();
        await refocusList(actionsList, `input[data-action="${id}"]`, 0);
      }),
    ];
    const onFocus = () => void load();
    window.addEventListener('focus', onFocus);
    ticker = setInterval(() => (now = new Date()), 60_000);
    armMidnight();
    return () => {
      for (const off of offs) off();
      window.removeEventListener('focus', onFocus);
      clearInterval(ticker);
      clearTimeout(midnight);
      clearTimeout(memosTimer);
      clearTimeout(dayNoteTimer);
      clearTimeout(daysTimer);
    };
  });

  // --- Capture field --- (its draft outlives the page: `homeDraft`)
  let busy = false;
  /** What a screen reader hears once a line is in the note of the day. */
  let added = $state('');
  async function addLine(text: string) {
    added = '';
    clearHomeDraft();
    const note = await sendDayLine(text);
    if (!note) return;
    dayNoteSeq++;
    dayNote = note;
    now = new Date();
    added = t('Ligne ajoutée à la note du jour.');
  }
  function choose(next: CaptureChoice) {
    choice = next;
    saveCaptureChoice(next);
  }
  async function captureKeydown(e: KeyboardEvent) {
    // Enter or Escape that ends an input method's composition only confirms or cancels it.
    if (composing(e)) return;
    if (e.key === 'Escape') {
      discardHomeDraft();
      return;
    }
    if (e.key !== 'Enter' || busy) return;
    e.preventDefault();
    const body = homeDraft.text.trim();
    if (choice === 'day') {
      if (body) void addLine(body);
      return;
    }
    if (!body) {
      navigate('/notes/new');
      return;
    }
    busy = true;
    try {
      const m = await api.createMemo({ body });
      clearHomeDraft();
      navigate(`/notes/${m.id}?focus=end`);
    } catch (err) {
      toastError(err);
    } finally {
      busy = false;
    }
  }

  // --- Items ---
  /** The event being prepared: its buttons wait, so that a double click prepares it once. */
  let preparing = $state<string | null>(null);
  async function prepareEvent(e: UpcomingEvent, focus: 'notes' | 'brief' = 'notes') {
    preparing = e.id;
    try {
      const m = await api.planMeeting(e.title, e.start, e.id);
      navigate(`/meetings/${m.id}?focus=${focus}`);
    } catch (err) {
      toastError(err);
    } finally {
      preparing = null;
    }
  }
  function meetingHref(m: MeetingSummary): string {
    return m.status === 'live' ? '/live' : `/meetings/${m.id}`;
  }
  const memoSub = (m: MemoSummary) => (m.confidential ? t('Confidentielle') : memoExcerpt(m));

  let actionsList: HTMLUListElement | undefined = $state();
  let allActionsLink: HTMLAnchorElement | undefined = $state();
  async function done(a: Action, box: HTMLInputElement) {
    if (!box.checked) return;
    const offerUndo = actionChange(a, true);
    try {
      await api.setActionStatus(a.id, 'done');
    } catch (err) {
      box.checked = false; // still open: the box says so
      toastError(err);
      return;
    }
    // The row leaves the list: the focus goes on to the next action (or « Tout voir »), not back
    // to the top of the window (as on the Décisions & actions screen, issue #291).
    const index = openActions.findIndex((x) => x.id === a.id);
    openActions = openActions.filter((x) => x.id !== a.id);
    offerUndo();
    // The last one takes the section (and « Tout voir ») with it.
    await refocusList(actionsList, 'input.tick', index, openActions.length ? allActionsLink : captureEl);
    void loadMeetings();
  }
</script>

{#snippet itemBody(i: DayItem)}
  <span class="h tnum">{time(i.at)}</span>
  <span class="body">
    {#if i.kind === 'meeting'}
      <span class="ti ellipsis">{i.meeting.title ?? t('Réunion sans titre')}</span>
      <span class="sub">
        {#if i.meeting.status === 'live'}<span class="pill live">{t('En direct')}</span>{:else}<span class="tnum">{duration(i.meeting.started_at, i.meeting.ended_at)}</span>{/if}
        {#if i.meeting.open_actions}<span class="pill acc"><Icon name="actions" size={11} /> {tn(i.meeting.open_actions, '{n} action', '{n} actions')}</span>{/if}
        {#if i.meeting.status === 'processing'}<span class="pill">{t('Traitement…')}</span>{/if}
        {#if i.meeting.status === 'error'}<span class="pill err"><Icon name="warn" size={11} /> {t('Erreur')}</span>{/if}
        {#if i.meeting.confidential}<span class="pill"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
      </span>
    {:else if i.kind === 'planned'}
      <span class="ti ellipsis">{i.meeting.title ?? t('Réunion sans titre')}</span>
      <span class="sub"><span class="pill acc"><Icon name="calendar" size={11} /> {Date.parse(i.meeting.started_at) < now.getTime() ? t('Prévue, non démarrée') : t('Prévue')}</span>
        {#if withNotes.has(i.meeting.id)}<span class="pill"><Icon name="notes" size={11} /> {t('Notes')}</span>{/if}
        {#if i.meeting.confidential}<span class="pill"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}</span>
    {:else if i.kind === 'event'}
      <span class="ti ellipsis">{i.event.title}</span>
      <span class="sub"><Icon name="calendar" size={12} /> {i.event.calendar ?? ''}</span>
    {:else}
      <span class="ti ellipsis">{memoListLabel(i.memo, i18n.lang)}</span>
      <span class="sub ellipsis">{#if i.memo.confidential}<Icon name="lock" size={11} /> {/if}{memoSub(i.memo)}</span>
    {/if}
  </span>
{/snippet}

{#if example}
  {#await import('../lib/example/ExampleMeeting.svelte') then { default: ExampleMeeting }}
    <ExampleMeeting />
  {/await}
{:else}
<div class="page scroll">
  <div class="today">
    <header>
      <p class="date faint small">{fullDate(now.toISOString())}</p>
      <h1>{t('Aujourd’hui')}</h1>
    </header>

    <!-- macOS: Sténo 1.x's app still installed next to Khairan (nothing elsewhere). -->
    <OldAppNotice onclosed={() => captureEl?.focus()} />

    <div class="capbox">
      <input
        bind:this={captureEl}
        class="capture"
        type="text"
        placeholder={choice === 'day' ? t('Ajouter à la note du jour…') : t('Écrire une nouvelle note…')}
        aria-label={choice === 'day' ? t('Ajouter à la note du jour…') : t('Écrire une nouvelle note…')}
        aria-describedby="capture-hint"
        autocomplete="off"
        bind:value={homeDraft.text}
        oninput={homeDraftTyped}
        onkeydown={captureKeydown}
      />
      <div class="seg-ctl" role="radiogroup" aria-label={t('Où écrire')} use:roving>
        <button type="button" role="radio" aria-checked={choice === 'day'} onclick={() => choose('day')}>{t('Note du jour')}</button>
        <button type="button" role="radio" aria-checked={choice === 'new'} onclick={() => choose('new')}>{t('Nouvelle note')}</button>
      </div>
    </div>
    <p class="hint faint small" id="capture-hint">
      <kbd>{t('Entrée')}</kbd>
      {choice === 'day' ? t('ajoute une ligne, avec l’heure, à la note du {date}.', { date: longDay }) : t('crée une note séparée et l’ouvre.')}
    </p>
    <p class="sr-only" role="status">{added}</p>

    {#if firstDay}
      <FirstDay bind:this={card} {calendar} onwrite={() => captureEl?.focus()} onhide={hideStart} onrecheck={loadMeetings} />
    {/if}

    <div class="cols" class:wide={layout === 'wide'}>
      <section class="day" class:wide-clock={wideClock()} aria-labelledby="day-h">
        <div class="sec"><h2 id="day-h">{t('La journée')}</h2></div>
        {#if day.allDay.length}
          <p class="allday small faint">
            <span>{t('Toute la journée')}</span>
            {#each day.allDay as e (e.id)}<span class="pill">{e.title}</span>{/each}
          </p>
        {/if}
        {#if dayNote}<DayNoteCard note={dayNote} />{/if}
        {#if previousDays}<p class="previous"><a href={href('/notes?days=1')}>{t('Notes des jours précédents')}</a></p>{/if}
        {#if timelineFailed}
          <p class="empty faint" role="alert">{t('La journée n’a pas pu être chargée.')}</p>
        {:else if loaded && !day.items.length && !dayNote}
          <p class="empty faint">{t('Rien encore aujourd’hui.')}</p>
        {/if}
        <ol class="tl" aria-labelledby="day-h">
          {#each day.items as i, n (itemKey(i))}
            {@const line = recallOf(i)}
            {#if n === day.nowIndex}<li class="nowline"><span role="separator" aria-label={nowLabel}>{nowLabel}</span></li>{/if}
            {#if i.kind === 'event'}
              <li class="ev next">
                {@render itemBody(i)}
                <button class="btn sm" disabled={preparing === i.event.id} onclick={() => prepareEvent(i.event)}>{t('Préparer')}</button>
                {#if line}
                  <button type="button" class="recall" disabled={preparing === i.event.id} onclick={() => prepareEvent(i.event, 'brief')}><span class="sr-only">{t('Avant la réunion :')} </span>{line}</button>
                {/if}
              </li>
            {:else}
              <li class="ev" class:note={i.kind === 'memo'}>
                <a class="evlink" href={href(i.kind === 'memo' ? `/notes/${i.memo.id}` : i.kind === 'meeting' ? meetingHref(i.meeting) : `/meetings/${i.meeting.id}?focus=notes`)}>
                  {@render itemBody(i)}
                </a>
                {#if line && i.kind === 'planned'}
                  <a class="recall" href={href(`/meetings/${i.meeting.id}?focus=brief`)}><span class="sr-only">{t('Avant la réunion :')} </span>{line}</a>
                {/if}
              </li>
            {/if}
          {/each}
          {#if day.nowIndex >= day.items.length && day.items.length}
            <li class="nowline"><span role="separator" aria-label={nowLabel}>{nowLabel}</span></li>
          {/if}
        </ol>
        <SummaryMissing {meetings} onhidden={() => captureEl?.focus()} />
      </section>

      {#if layout && (openActions.length || recentShown.length)}
        <aside class="rail">
          {#if openActions.length}
            <section aria-labelledby="act-h">
              <div class="sec">
                <h2 id="act-h">{t('Actions ouvertes')}</h2>
                <a href={href('/actions')} bind:this={allActionsLink}>{t('Tout voir')}</a>
              </div>
              <ul class="card" bind:this={actionsList}>
                {#each openActions as a (a.id)}
                  <li class="act">
                    <input class="tick" data-action={a.id} type="checkbox" onchange={(e) => done(a, e.currentTarget)} aria-label={t('Fait : {text}', { text: a.text })} />
                    <span>
                      <span class="txt">{a.text}</span>
                      <span class="m small faint">
                        {ownerName(a)}{#if a.due}{' · '}{#if isOverdue(a)}<DueDate action={a} />{:else}{shortDate(a.due)}{/if}{/if}
                        · <a href={href(`/meetings/${a.meeting_id}`)}>{a.meeting_title ?? t('Réunion')}</a>
                      </span>
                    </span>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}

          {#if recentShown.length}
            <section aria-labelledby="rec-h">
              <div class="sec">
                <h2 id="rec-h">{t('Notes récentes')}</h2>
                <a href={href('/notes')}>{t('Toutes les notes')}</a>
              </div>
              <ul class="card">
                {#each recentShown as m (m.id)}
                  <li class="nt">
                    <a href={href(`/notes/${m.id}`)}>
                      <span class="row">
                        <span class="ti grow ellipsis">{memoListLabel(m, i18n.lang)}</span>
                        {#if m.confidential}<span class="lock" title={t('Confidentielle')}><Icon name="lock" size={12} /><span class="sr-only">{t('Confidentielle')}</span></span>{/if}
                        <span class="small faint">{relDay(m.updated_at)}</span>
                      </span>
                      {#if memoExcerpt(m)}<span class="ex small faint ellipsis">{memoExcerpt(m)}</span>{/if}
                    </a>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
        </aside>
      {/if}
    </div>
  </div>
</div>
{/if}

<style>
  .page { height: 100%; }
  .today { container-type: inline-size; padding: 24px 28px 32px; max-width: 1100px; margin: 0 auto; }
  h1 { font-size: var(--fs-h2); margin: 2px 0 14px; }
  /* The field and its two choices look like one box; its ring shows where the typing goes. */
  .capbox {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding-right: 5px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--field-border);
    box-shadow: var(--shadow-xs);
  }
  .capbox:has(.capture:focus-visible) { border-color: var(--focus); box-shadow: var(--field-ring); }
  .capture {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 0 0 14px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }
  .capture:focus-visible { outline: none; }
  .capbox .seg-ctl { flex: none; align-self: center; white-space: nowrap; }
  .hint { margin: 6px 2px 0; }
  .cols { display: grid; grid-template-columns: minmax(0, 1fr) 260px; gap: 24px; align-items: start; }
  .cols.wide { grid-template-columns: minmax(0, 1fr); }
  @container (max-width: 900px) {
    .cols { grid-template-columns: minmax(0, 1fr); }
  }
  .sec { display: flex; justify-content: space-between; align-items: baseline; font-size: 12px; margin: 18px 0 8px; }
  .sec h2 { margin: 0; font-size: 12px; font-weight: 650; color: var(--text-2); }
  .sec a { font-weight: 500; color: var(--accent-text); text-decoration: none; }
  .sec a:hover { text-decoration: underline; }
  .allday { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; margin-bottom: 8px; }
  .empty { margin: 8px 0; }
  .previous { margin: 0 0 8px; font-size: 12px; text-align: right; }
  .previous a { display: inline-block; min-height: 24px; line-height: 24px; font-weight: 500; color: var(--accent-text); text-decoration: none; }
  .previous a:hover { text-decoration: underline; }
  /* The column of the hours: « 09:30 », or « 12:45 PM » (`wide-clock`). */
  .day { --hours: 46px; }
  .day.wide-clock { --hours: 58px; }
  .tl { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .ev {
    display: grid;
    grid-template-columns: var(--hours) minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 8px 10px;
    border-radius: 9px;
    background: var(--surface);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .ev.next { background: transparent; box-shadow: inset 0 0 0 1px var(--line); }
  .ev.note { box-shadow: inset 3px 0 0 var(--accent), inset 0 0 0 1px var(--line); }
  .evlink { grid-column: 1 / -1; display: grid; grid-template-columns: var(--hours) minmax(0, 1fr); gap: 10px; align-items: center; color: inherit; text-decoration: none; margin: -8px -10px; padding: 8px 10px; border-radius: 9px; }
  .evlink:hover { background: var(--hover); }
  .recall {
    grid-column: 2 / -1;
    justify-self: start;
    min-height: 24px;
    line-height: 24px;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    text-align: left;
    color: var(--accent-text);
    text-decoration: none;
    cursor: pointer;
  }
  .recall:hover { text-decoration: underline; }
  .h { color: var(--text-2); font-size: 12px; white-space: nowrap; }
  .body { display: flex; flex-direction: column; min-width: 0; gap: 2px; }
  .ti { font-weight: 600; font-size: 13.5px; }
  .sub { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; color: var(--text-2); font-size: 12px; min-width: 0; }
  .nowline { display: flex; align-items: center; gap: 8px; font-size: var(--fs-micro); color: var(--accent-text); }
  .nowline::after { content: ''; flex: 1; height: 1px; background: var(--accent); opacity: 0.5; }
  .nowline [role='separator'] { flex: none; }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 19px;
    padding: 0 7px;
    border-radius: var(--r-pill);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: var(--fs-micro);
    font-weight: 500;
    color: var(--text-2);
  }
  .pill.acc { background: var(--accent-soft); color: var(--accent-text); box-shadow: none; }
  .pill.err { background: var(--err-soft); color: var(--err-text); box-shadow: none; }
  .pill.live { background: var(--live-soft); color: var(--live-text); box-shadow: none; }
  .rail { min-width: 0; }
  .card { list-style: none; margin: 0; padding: 4px 12px; background: var(--surface); border-radius: 10px; box-shadow: inset 0 0 0 1px var(--line); }
  .act { display: flex; gap: 8px; padding: 7px 0; border-bottom: 1px solid var(--line); }
  .act:last-child, .nt:last-child { border-bottom: 0; }
  .act .txt, .act .m { display: block; }
  .tick { margin-top: 3px; flex: none; }
  .nt { padding: 7px 0; border-bottom: 1px solid var(--line); }
  .nt a { display: flex; flex-direction: column; gap: 2px; color: inherit; text-decoration: none; min-width: 0; }
  .nt .row { display: flex; gap: 6px; align-items: baseline; }
  .lock { color: var(--text-3); display: inline-flex; }
</style>
