<script lang="ts">
  // The frame of the phone app: the four tabs with their piles of pages, the sheets above them, and
  // the questions and messages of the shared code. It alone knows how the screen is shared out (`room.svelte.ts`): a page is
  // the same one whether it has the whole screen or stands beside a list, and moves from one to the other without being made again.
  import { onMount, tick, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { api, onEvent } from '../lib/api';
  import { i18n, t } from '../lib/i18n.svelte';
  import { setPrefs } from '../lib/prefs.svelte';
  import { initProjects } from '../lib/projects.svelte';
  import { toastError } from '../lib/ui.svelte';
  import ActionSheet from './components/ActionSheet.svelte';
  import CouldNotOpen from './components/CouldNotOpen.svelte';
  import Dialogs from './components/Dialogs.svelte';
  import FoldersSheet from './components/FoldersSheet.svelte';
  import Late from './components/Late.svelte';
  import ListeningCover from './components/ListeningCover.svelte';
  import RecordingBar from './components/RecordingBar.svelte';
  import RecordingCover from './components/RecordingCover.svelte';
  import RecordSheet from './components/RecordSheet.svelte';
  import MeetingMenu from './components/MeetingMenu.svelte';
  import NothingChosen from './components/NothingChosen.svelte';
  import NoteMenu from './components/NoteMenu.svelte';
  import PageOf from './components/PageOf.svelte';
  import TabBar from './components/TabBar.svelte';
  import TagsSheet from './components/TagsSheet.svelte';
  import Toasts from './components/Toasts.svelte';
  import PullSpin from './components/PullSpin.svelte';
  import { sayAgreed } from './aiAgreement.svelte';
  import { comeBack, findPlaces, followLeaving } from './comeBack.svelte';
  import { isGivenBack, keepFocus, toPage } from './focus';
  import { edgeBack } from './gestures';
  import { followSight } from './inSight.svelte';
  import { hideInSwitcher, lightClock, onSystemBack, setAppearance, tellLanguage } from './native';
  import { back, isWhole, nav, ROOT, shownLayers, startNavigation, TABS, topEntry, touched, viewOf, wayBack, type Tab, type View } from './nav.svelte';
  import { paneName, tabName } from './pageName';
  import { layout, startRoom } from './room.svelte';
  import ActionsPage from './pages/ActionsPage.svelte';
  import MeetingsPage from './pages/MeetingsPage.svelte';
  import NotesPage from './pages/NotesPage.svelte';
  import TodayPage from './pages/TodayPage.svelte';
  import WelcomePage from './pages/WelcomePage.svelte';
  import { refreshCalendar } from './phoneCalendar.svelte';
  import { wideClock } from './numbers';
  import { elsewhere, followListening, listening } from './listening.svelte';
  import { pullDown } from './pull';
  import { secretShown } from './secret.svelte';
  import { followQuestions } from './questions.svelte';
  import { followRecording, rec } from './recording.svelte';
  import { followSpeech } from './speech.svelte';
  import { sheets } from './sheets.svelte';
  import { startSync, sync, syncNow } from './sync.svelte';
  import { isAndroid, screen } from './system.svelte';
  import { followShared } from './followShared';
  import { followTouched } from './touched';
  import { followWatch } from './watch.svelte';
  import { welcome } from './welcome.svelte';

  startNavigation();
  if (!welcome.open) comeBack();
  let ready = $state(false);
  /** Why nothing could be opened. */
  let broken = $state<string | null>(null);
  onMount(() => {
    initProjects();
    const read = () =>
      api.getSettings().then(
        (s) => {
          setPrefs(s);
          void setAppearance(s.profile.theme === 'light' || s.profile.theme === 'dark' ? s.profile.theme : 'system').catch(() => {});
          ready = true;
          broken = null;
        },
        (e) => {
          if (ready) toastError(e);
          else broken = e instanceof Error ? e.message : String(e);
        },
      );
    void read();
    const stopRoom = startRoom();
    const stopSync = startSync();
    const stopRecording = followRecording();
    const stopQuestions = followQuestions();
    const stopSight = followSight();
    const stopListening = followListening();
    const stopSpeech = followSpeech();
    const stopWatch = followWatch();
    const stopTouched = followTouched();
    const stopLeaving = followLeaving();
    void refreshCalendar();
    const shown = () => document.visibilityState === 'visible' && void refreshCalendar();
    document.addEventListener('visibilitychange', shown);
    // Android keeps the page when the language of the phone changes (`configChanges`).
    const relearn = () => void read();
    window.addEventListener('languagechange', relearn);
    const offs = [onEvent('steno://settings', () => void read()), onSystemBack(back)];
    return () => {
      for (const off of offs) off();
      stopRoom();
      stopSync();
      stopRecording();
      stopQuestions();
      stopSight();
      stopListening();
      stopSpeech();
      stopWatch();
      stopTouched();
      stopLeaving();
      document.removeEventListener('visibilitychange', shown);
      window.removeEventListener('languagechange', relearn);
    };
  });
  // The words the core and the system's own sheets use.
  $effect(() => {
    document.documentElement.lang = i18n.lang;
    document.documentElement.classList.toggle('wide-clock', wideClock());
    void tellLanguage(i18n.lang).catch(() => {});
  });

  // Said before the app had a use for it.
  $effect(() => {
    if (ready) sayAgreed();
  });

  // The pages found again are made by now.
  $effect(() => {
    if (ready) return untrack(findPlaces);
  });

  // What another app shared waits for this one to be open.
  $effect(() => {
    if (ready) return untrack(followShared);
  });

  // The bar of the recording names the meeting on every page.
  $effect(() => {
    document.documentElement.classList.toggle('on-air', !!rec.meeting);
  });
  const secret = $derived(secretShown() || !!rec.meeting?.confidential);
  $effect(() => {
    void hideInSwitcher(secret).catch(toastError);
  });

  /** The first opening, instead of « Aujourd’hui ». */
  const first = $derived(welcome.open && nav.tab === 'today');
  const dark = $derived(first && !nav.piles.today.length);
  const darkTop = $derived(dark || topEntry()?.page.kind === 'link');
  $effect(() => {
    void lightClock(darkTop, dark).catch(() => {});
  });
  let pull = $state({ px: 0, ready: false, busy: false });
  async function pulled() {
    pull.busy = true;
    await syncNow();
    pull.busy = false;
  }

  /** A tab is made the first time it is shown, and stays. */
  const made = $state<Record<Tab, boolean>>({ today: true, notes: false, meetings: false, actions: false });
  $effect.pre(() => {
    made[nav.tab] = true;
  });
  const top = $derived(topEntry());
  const covered = $derived(shownLayers.count > 0);
  /** One at a time above the app: the meeting recorded here, or one that a computer listens to. */
  const there = $derived(listening.open && !rec.open ? elsewhere(listening.open) : null);
  $effect(() => {
    if (rec.open) listening.open = null;
  });
  /** It leaves the tabs their place on a side: they stay in reach. */
  const beside = $derived(layout.side !== 'none' && !layout.table && (rec.open || !!there));
  const railCovered = $derived(shownLayers.count > (beside ? 1 : 0));

  $effect.pre(() => {
    nav.bare = first;
  });
  /** Where the page `i` of a tab is: its list, beside it, alone, or under another. */
  const place = (v: View, i: number) => (i === v.page ? (v.list === null ? 'alone' : 'page') : i === v.list ? 'list' : 'hidden');
  const views = $derived(Object.fromEntries(TABS.map((tab) => [tab, viewOf(tab)])) as Record<Tab, View>);
  /** What is in a narrow part of the screen has its lines stacked, whatever the rest does. */
  const stacked = (at: string) => layout.stacked[at === 'list' ? 'list' : at === 'page' ? 'page' : 'all'];
  /** Written in, above the fold: the keyboard has the other half. */
  const swapped = $derived(!!layout.table && screen.keyboard && nav.at[nav.tab] === (nav.piles[nav.tab][views[nav.tab].list ?? ROOT]?.key ?? 0));

  /** A page that a keyboard or a screen reader goes to is as one that is touched. One the app gives the focus back to is not: another may
   * have opened above it, which is not drawn yet. */
  const reached = (key: number) => !isGivenBack() && touched(key);
  /** A keyboard plugged in: Escape goes back, and from a page beside its list to that list. F6 goes from one to the other. */
  function keys(e: KeyboardEvent) {
    if (e.defaultPrevented || e.isComposing) return;
    const { list, page } = views[nav.tab];
    const inPage = !!document.activeElement?.closest('[data-place="page"]');
    if (e.key === 'Escape') {
      const way = wayBack(nav.tab);
      const here = list === null ? page : inPage ? page : list;
      if (covered || (way && way.key === nav.piles[nav.tab][here ?? ROOT]?.key)) {
        e.preventDefault();
        back();
        return;
      }
      if (!inPage) return;
    } else if (e.key !== 'F6') return;
    if (covered || list === null) return;
    e.preventDefault();
    const pane = document.querySelector<HTMLElement>(`.pane:not(.off) > [data-place="${inPage ? 'list' : 'page'}"]`);
    const line = inPage ? pane?.querySelector<HTMLElement>('[aria-current]') : null;
    if (line) line.focus({ preventScroll: true });
    else if (pane) toPage(pane);
  }

  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  /** iPhone: the page comes from the right. Android: it slides a little as it appears. */
  function slide(_: HTMLElement) {
    return {
      duration: nav.instant || reduced.matches ? 0 : isAndroid ? 220 : 340,
      easing: cubicOut,
      css: (x: number, u: number) => (isAndroid ? `opacity: ${x}; transform: translateX(${u * 72}px)` : `transform: translateX(${u * 100}%)`),
    };
  }
  /** The reader is told where it is: the focus goes to the page once nothing covers it any more (the sheet that opened it, a recording that
   * ends), and then back to what opened it. */
  function arrive(node: HTMLElement) {
    const giveBack = keepFocus();
    let told = false;
    $effect(() => {
      if (told || covered) return;
      told = true;
      queueMicrotask(() => {
        if (!node.contains(document.activeElement)) toPage(node);
      });
    });
    return {
      destroy() {
        // Once the page under it can be reached.
        void tick().then(() => giveBack(() => !shownLayers.count));
      },
    };
  }
</script>

<svelte:window onkeydown={keys} />

<div class="frame" class:swapped use:edgeBack>
  <main class="pages" inert={covered}>
    {#if ready}
      {#each TABS as tab (tab)}
        {@const pile = nav.piles[tab]}
        {@const v = views[tab]}
        <div class="pane" class:off={nav.tab !== tab} inert={nav.tab !== tab}>
          {#if made[tab]}
            {@const at = place(v, ROOT)}
            <div class="pg" class:whole={tab === 'today' && welcome.open} class:left={at === 'hidden'} class:still={nav.instant} class:xl={stacked(at)} inert={at === 'hidden'} role="region" aria-label={tab === 'today' && welcome.open ? 'Khairan' : tabName(tab)} data-page data-place={at} data-tab={tab} onpointerdowncapture={() => touched(0)} onfocusincapture={() => reached(0)} use:pullDown={{ enabled: () => sync.isOn && !pull.busy, pulled: (px, ready) => ((pull.px = px), (pull.ready = ready)), go: () => void pulled() }}>
              {#if tab === 'today' && welcome.open}<WelcomePage />{:else if tab === 'today'}<TodayPage />{:else if tab === 'notes'}<NotesPage />{:else if tab === 'meetings'}<MeetingsPage />{:else}<ActionsPage />{/if}
            </div>
          {/if}
          {#each pile as entry, i (entry.key)}
            {@const at = place(v, i)}
            <div
              class="pg"
              class:whole={isWhole(entry.page)}
              class:left={at === 'hidden'}
              class:still={nav.instant}
              class:xl={stacked(at)}
              inert={at === 'hidden'}
              role="region"
              aria-label={paneName(entry.page)}
              onpointerdowncapture={() => touched(entry.key)}
              onfocusincapture={() => reached(entry.key)}
              data-page
              data-place={at}
              data-tab={tab}
              data-kind={entry.page.kind}
              transition:slide
              use:arrive
              onoutrostart={(e) => (e.currentTarget.dataset.left = '')}
            >
              <PageOf {entry} />
            </div>
          {/each}
          {#if v.list !== null && v.page === null}
            <div class="pg nothing" data-place="page"><NothingChosen {tab} list={pile[v.list]?.page ?? null} /></div>
          {/if}
          {#if (v.list ?? v.page) === ROOT && nav.tab === tab}<PullSpin {...pull} />{/if}
        </div>
      {/each}
    {:else}
      <div class="start" data-scroll>
        {#if broken !== null}
          <CouldNotOpen why={broken} />
        {:else}
          <Late long={t('Préparation de vos notes…')} />
        {/if}
      </div>
    {/if}
  </main>
  {#if broken === null && (top?.page.kind !== 'search' || layout.side !== 'none') && !isWhole(top?.page) && !first}<div class="bar" class:over={beside && !railCovered} inert={railCovered}>{#if rec.meeting && !screen.keyboard && !screen.writing}<div class="going" inert={beside}><RecordingBar /></div>{/if}<TabBar /></div>{/if}
  <!-- The bar of the note being written, above the keyboard. -->
  <div id="strip"></div>
  <div id="layers"></div>
  <Toasts />
</div>

{#if sheets.note}{#key sheets.note.id}<NoteMenu note={sheets.note} />{/key}{/if}
{#if sheets.meeting}{#key sheets.meeting.id}<MeetingMenu meeting={sheets.meeting} />{/key}{/if}
{#if sheets.action}{#key sheets.action.id}<ActionSheet action={sheets.action} />{/key}{/if}
{#if sheets.tags}<TagsSheet {...sheets.tags} />{/if}
{#if sheets.folders}<FoldersSheet />{/if}
{#if there}{#key there.meeting}<ListeningCover meeting={there} />{/key}{/if}
{#if rec.open && rec.meeting}<RecordingCover meeting={rec.meeting} />{/if}
{#if sheets.record}{#key sheets.record}<RecordSheet {...sheets.record} />{/key}{/if}
<Dialogs />

<style>
  .frame, .pages, .pane { position: absolute; inset: 0; overflow: hidden; }
  .off { visibility: hidden; }
  .start { display: grid; grid-template-columns: minmax(0, 1fr); align-content: safe center; height: 100%; padding: var(--safe-t) var(--side) var(--safe-b); overflow: hidden auto; text-align: center; }
  .pg { outline: none; }
  /* A page under another stays until the one above has arrived. */
  .left { visibility: hidden; transition: visibility 0s 360ms; }
  .left.still { transition: none; }
  .left:global(.peek) { visibility: visible; transition: none; }
  .bar, .going { display: contents; }
  .over > :global(.rail) { z-index: 51; }
  .nothing { display: grid; align-content: center; padding-top: 0; }
  .nothing > :global(.none) { padding-top: 0; }
  #strip { position: absolute; left: var(--page-l); right: var(--rail-r); bottom: calc(var(--tabs-h) + var(--safe-b)); z-index: 29; }
  :global(.wr) #strip { bottom: 0; padding-bottom: var(--safe-b); background: var(--bg); }
  :global(.kb) #strip { bottom: 0; padding-bottom: 0; }
  /* On a table, the page is above the fold and so is its bar. */
  :global(.table) #strip { bottom: max(0px, 100% - var(--fold-top)); left: 0; padding-bottom: 0; }
  /* The keyboard is on the lower half: the bar is on it, or above the fold when it would be in it. */
  :global(.table.kb) #strip { --bar-h: calc(var(--touch) + 3px); bottom: clamp(0px, (var(--fold-bottom) + var(--bar-h) - 100%) * 999, max(0px, 100% - var(--fold-top))); }
  #layers { position: absolute; inset: 0; z-index: 50; pointer-events: none; }
  #layers > :global(*) { pointer-events: auto; }
</style>
