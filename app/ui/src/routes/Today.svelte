<script lang="ts">
  // The home screen (« Aujourd’hui »): a capture field, the day's meetings and notes in time order
  // with a « now » line, and a rail with the open actions and the recent notes. Nothing starts on
  // its own, and it never asks for the calendar permission by itself (on the first day, the start
  // card offers it: #1317).
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import { actionChange, onActionUndone } from '../lib/actionUndo';
  import { href, navigate, router } from '../lib/router.svelte';
  import { EXAMPLE_PATH } from '../lib/example/id';
  import type { Action, MeetingSummary, MemoSummary, MemosChanged, Meeting, UpcomingEvent } from '../lib/types';
  import { buildDay, msUntilMidnight, sameLocalDay, type DayItem } from '../lib/today';
  import { isOverdue, overdueFirst } from '../lib/group';
  import { applyMemoChange, memoExcerpt, memoListLabel } from '../lib/memos';
  import { MemoReads } from '../lib/memoReads';
  import { duration, fullDate, isoDate, relDay, shortDate, time } from '../lib/format';
  import { ownerName } from '../lib/components/speakers';
  import { refocusList, toastError } from '../lib/ui.svelte';
  import { live } from '../lib/live.svelte';
  import { clearHomeDraft, discardHomeDraft, homeDraft, homeDraftTyped } from '../lib/homeDraft.svelte';
  import { composing } from '../lib/composition';
  import DueDate from '../lib/components/DueDate.svelte';
  import FirstDay from '../lib/components/FirstDay.svelte';
  import { firstDayHidden, hideFirstDay } from '../lib/firstDay';
  import Icon from '../lib/components/Icon.svelte';
  import OldAppNotice from '../lib/components/OldAppNotice.svelte';
  import { i18n, t, tn } from '../lib/i18n.svelte';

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
  const day = $derived(buildDay({ now, meetings, planned, events, memos: dayMemos }));

  // A newer load replaces an older one still in flight (meetings and notes each have their own).
  // Each source keeps what it last loaded when another fails; the timeline only claims the day is
  // empty once its own sources have loaded (`null`: not loaded yet).
  let meetingsSeq = 0;
  let memosSeq = 0;
  let meetingsOk = $state<boolean | null>(null);
  let memosOk = $state<boolean | null>(null);
  const timelineFailed = $derived(meetingsOk === false || memosOk === false);
  const loaded = $derived(meetingsOk === true && memosOk === true);
  /** The rail's own read of the notes: their latest ones, whatever their date. */
  let recentOk = $state(false);

  // --- The first day (#1317) ---
  let startHidden = $state(firstDayHidden());
  const firstDay = $derived(!startHidden && loaded && recentOk && anyMeeting === false && !recent.length && !dayMemos.length);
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
    if (layout === null && meetingsOk !== null && memosOk !== null) {
      layout = untrack(() => (openActions.length || recent.length ? 'rail' : 'wide'));
    }
  });
  let toasted = false;

  /** Everything: on opening, on focus and at midnight. */
  async function load() {
    await Promise.all([loadMeetings(), loadMemos()]);
  }

  /** The meetings, the calendar and the open actions: what meetings and reports change. */
  async function loadMeetings() {
    const my = ++meetingsSeq;
    now = new Date();
    const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    const [m, up, actions, any] = await Promise.allSettled([
      api.listMeetings({ from: isoDate(yesterday), planned: false }),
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
    anyMeeting = any.status === 'fulfilled' ? any.value.length > 0 : null;
    // The timeline says by itself (alert) that its sources failed: only the actions rail toasts.
    const failure = actions.status === 'rejected' ? actions.reason : undefined;
    if (!failure) toasted = false;
    else if (!toasted) {
      toasted = true; // once, until a load succeeds: focus and event reloads do not repeat it
      toastError(failure);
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
      reads.read(api.listMemoSummaries({ limit: RAIL_ITEMS }), { limit: RAIL_ITEMS }).then((p) => {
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
    const inDay = applyMemoChange(dayMemos, ev, { keep: (m) => sameLocalDay(m.created_at, now), complete: dayMemos.length < DAY_MEMOS });
    // The rail never pages: shorter than its cap, it holds every note.
    const inRail = applyMemoChange(recent, ev, { limit: RAIL_ITEMS, complete: recent.length < RAIL_ITEMS });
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
    };
  });

  // --- Capture field --- (its draft outlives the page: `homeDraft`)
  let busy = false;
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
  async function prepareEvent(e: UpcomingEvent) {
    try {
      const m = await api.planMeeting(e.title, e.start, e.id);
      navigate(`/meetings/${m.id}?focus=notes`);
    } catch (err) {
      toastError(err);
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
  const itemKey = (i: DayItem) => (i.kind === 'event' ? `e-${i.event.id}` : i.kind === 'memo' ? `n-${i.memo.id}` : `${i.kind}-${i.meeting.id}`);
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

    <input
      bind:this={captureEl}
      class="capture"
      type="text"
      placeholder={t('Écrire une note…')}
      aria-label={t('Écrire une note…')}
      autocomplete="off"
      bind:value={homeDraft.text}
      oninput={homeDraftTyped}
      onkeydown={captureKeydown}
    />

    {#if firstDay}
      <FirstDay bind:this={card} {calendar} onwrite={() => captureEl?.focus()} onhide={hideStart} onrecheck={loadMeetings} />
    {/if}

    <div class="cols" class:wide={layout === 'wide'}>
      <section aria-labelledby="day-h">
        <div class="sec"><h2 id="day-h">{t('La journée')}</h2></div>
        {#if day.allDay.length}
          <p class="allday small faint">
            <span>{t('Toute la journée')}</span>
            {#each day.allDay as e (e.id)}<span class="pill">{e.title}</span>{/each}
          </p>
        {/if}
        {#if timelineFailed}
          <p class="empty faint" role="alert">{t('La journée n’a pas pu être chargée.')}</p>
        {:else if loaded && !day.items.length}
          <p class="empty faint">{t('Rien encore aujourd’hui.')}</p>
        {/if}
        <ol class="tl" aria-labelledby="day-h">
          {#each day.items as i, n (itemKey(i))}
            {#if n === day.nowIndex}<li class="nowline"><span role="separator" aria-label={nowLabel}>{nowLabel}</span></li>{/if}
            {#if i.kind === 'event'}
              <li class="ev next">
                {@render itemBody(i)}
                <button class="btn sm" onclick={() => prepareEvent(i.event)}>{t('Préparer')}</button>
              </li>
            {:else}
              <li class="ev" class:note={i.kind === 'memo'}>
                <a class="evlink" href={href(i.kind === 'memo' ? `/notes/${i.memo.id}` : i.kind === 'meeting' ? meetingHref(i.meeting) : `/meetings/${i.meeting.id}?focus=notes`)}>
                  {@render itemBody(i)}
                </a>
              </li>
            {/if}
          {/each}
          {#if day.nowIndex >= day.items.length && day.items.length}
            <li class="nowline"><span role="separator" aria-label={nowLabel}>{nowLabel}</span></li>
          {/if}
        </ol>
      </section>

      {#if layout && (openActions.length || recent.length)}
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

          {#if recent.length}
            <section aria-labelledby="rec-h">
              <div class="sec">
                <h2 id="rec-h">{t('Notes récentes')}</h2>
                <a href={href('/notes')}>{t('Toutes les notes')}</a>
              </div>
              <ul class="card">
                {#each recent as m (m.id)}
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
  .capture {
    width: 100%;
    height: 44px;
    padding: 0 14px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--field-border);
    box-shadow: var(--shadow-xs);
    color: var(--text);
    font: inherit;
    font-size: 14px;
  }
  .capture:focus-visible { border-color: var(--focus); box-shadow: var(--field-ring); outline: none; }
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
  .tl { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .ev {
    display: grid;
    grid-template-columns: 46px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 8px 10px;
    border-radius: 9px;
    background: var(--surface);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .ev.next { background: transparent; box-shadow: inset 0 0 0 1px var(--line); }
  .ev.note { box-shadow: inset 3px 0 0 var(--accent), inset 0 0 0 1px var(--line); }
  .evlink { grid-column: 1 / -1; display: grid; grid-template-columns: 46px minmax(0, 1fr); gap: 10px; align-items: center; color: inherit; text-decoration: none; margin: -8px -10px; padding: 8px 10px; border-radius: 9px; }
  .evlink:hover { background: var(--hover); }
  .h { color: var(--text-2); font-size: 12px; }
  .body { display: flex; flex-direction: column; min-width: 0; gap: 2px; }
  .ti { font-weight: 600; font-size: 13.5px; }
  .sub { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; color: var(--text-2); font-size: 12px; min-width: 0; }
  .nowline { display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--accent-text); }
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
