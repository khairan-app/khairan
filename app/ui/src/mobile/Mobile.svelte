<script lang="ts">
  // The frame of the phone app: the four tabs with their piles of pages, the sheets above them, and
  // the questions and messages of the shared code.
  import { onMount } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { api, onEvent } from '../lib/api';
  import { i18n, t } from '../lib/i18n.svelte';
  import { setPrefs } from '../lib/prefs.svelte';
  import { initProjects } from '../lib/projects.svelte';
  import { toastError } from '../lib/ui.svelte';
  import ActionSheet from './components/ActionSheet.svelte';
  import Dialogs from './components/Dialogs.svelte';
  import Empty from './components/Empty.svelte';
  import FoldersSheet from './components/FoldersSheet.svelte';
  import Late from './components/Late.svelte';
  import RecordingBar from './components/RecordingBar.svelte';
  import RecordingCover from './components/RecordingCover.svelte';
  import RecordSheet from './components/RecordSheet.svelte';
  import MeetingMenu from './components/MeetingMenu.svelte';
  import NoteMenu from './components/NoteMenu.svelte';
  import PageOf from './components/PageOf.svelte';
  import TabBar from './components/TabBar.svelte';
  import TagsSheet from './components/TagsSheet.svelte';
  import Toasts from './components/Toasts.svelte';
  import PullSpin from './components/PullSpin.svelte';
  import { keepFocus } from './focus';
  import { edgeBack } from './gestures';
  import { hideInSwitcher, lightClock, onSystemBack, setAppearance, tellLanguage } from './native';
  import { back, isWhole, nav, shownLayers, startNavigation, TABS, topEntry, type Tab } from './nav.svelte';
  import ActionsPage from './pages/ActionsPage.svelte';
  import MeetingsPage from './pages/MeetingsPage.svelte';
  import NotesPage from './pages/NotesPage.svelte';
  import TodayPage from './pages/TodayPage.svelte';
  import WelcomePage from './pages/WelcomePage.svelte';
  import { refreshCalendar } from './phoneCalendar.svelte';
  import { wideClock } from './numbers';
  import { pullDown } from './pull';
  import { secretShown } from './secret.svelte';
  import { followRecording, rec } from './recording.svelte';
  import { followSpeech } from './speech.svelte';
  import { sheets } from './sheets.svelte';
  import { startSync, sync, syncNow } from './sync.svelte';
  import { isAndroid, screen } from './system.svelte';
  import { followTouched } from './touched';
  import { followWatch } from './watch.svelte';
  import { welcome } from './welcome.svelte';

  startNavigation();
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
    const stopSync = startSync();
    const stopRecording = followRecording();
    const stopSpeech = followSpeech();
    const stopWatch = followWatch();
    const stopTouched = followTouched();
    void refreshCalendar();
    if (isAndroid) void onSystemBack(back);
    const shown = () => document.visibilityState === 'visible' && void refreshCalendar();
    document.addEventListener('visibilitychange', shown);
    // Android keeps the page when the language of the phone changes (`configChanges`).
    const relearn = () => void read();
    window.addEventListener('languagechange', relearn);
    const offs = [onEvent('steno://settings', () => void read())];
    return () => {
      for (const off of offs) off();
      stopSync();
      stopRecording();
      stopSpeech();
      stopWatch();
      stopTouched();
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
  const darkTop = $derived(first && !nav.piles.today.length ? true : topEntry()?.page.kind === 'link');
  $effect(() => {
    void lightClock(darkTop).catch(() => {});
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

  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  /** iPhone: the page comes from the right. Android: it slides a little as it appears. */
  function slide(_: HTMLElement) {
    return {
      duration: nav.instant || reduced.matches ? 0 : isAndroid ? 220 : 340,
      easing: cubicOut,
      css: (x: number, u: number) => (isAndroid ? `opacity: ${x}; transform: translateX(${u * 72}px)` : `transform: translateX(${u * 100}%)`),
    };
  }
  /** The reader is told where it is: the focus goes to the page, and back to what opened it. */
  function arrive(node: HTMLElement) {
    const giveBack = keepFocus();
    queueMicrotask(() => {
      if (!node.contains(document.activeElement)) node.focus({ preventScroll: true });
    });
    return {
      destroy() {
        giveBack(() => !shownLayers.count);
      },
    };
  }
</script>

<div class="frame" use:edgeBack>
  <main class="pages" inert={covered}>
    {#if ready}
      {#each TABS as tab (tab)}
        {@const pile = nav.piles[tab]}
        <div class="pane" class:off={nav.tab !== tab} inert={nav.tab !== tab}>
          {#if made[tab]}
            <div class="pg" class:whole={tab === 'today' && welcome.open} class:left={pile.length > 0} class:still={nav.instant} inert={pile.length > 0} data-page data-tab={tab} use:pullDown={{ enabled: () => sync.isOn && !pull.busy, pulled: (px, ready) => ((pull.px = px), (pull.ready = ready)), go: () => void pulled() }}>
              {#if tab === 'today' && welcome.open}<WelcomePage />{:else if tab === 'today'}<TodayPage />{:else if tab === 'notes'}<NotesPage />{:else if tab === 'meetings'}<MeetingsPage />{:else}<ActionsPage />{/if}
            </div>
          {/if}
          {#each pile as entry, i (entry.key)}
            <div
              class="pg"
              class:whole={isWhole(entry.page)}
              class:left={i < pile.length - 1}
              class:still={nav.instant}
              inert={i < pile.length - 1}
              tabindex="-1"
              data-page
              data-tab={tab}
              data-kind={entry.page.kind}
              transition:slide
              use:arrive
              onoutrostart={(e) => (e.currentTarget.dataset.left = '')}
            >
              <PageOf {entry} />
            </div>
          {/each}
          {#if !pile.length && nav.tab === tab}<PullSpin {...pull} />{/if}
        </div>
      {/each}
    {:else}
      <div class="start">
        {#if broken !== null}
          <Empty icon="notes" title={t('Khairan n’a pas pu s’ouvrir')} text={broken} />
        {:else}
          <Late long={t('Préparation de vos notes…')} />
        {/if}
      </div>
    {/if}
  </main>
  {#if broken === null && top?.page.kind !== 'search' && !isWhole(top?.page) && !first}<div class="bar" inert={covered}>{#if rec.meeting && !screen.keyboard && !screen.writing}<RecordingBar />{/if}<TabBar /></div>{/if}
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
{#if rec.open && rec.meeting}<RecordingCover meeting={rec.meeting} />{/if}
{#if sheets.record}{#key sheets.record}<RecordSheet {...sheets.record} />{/key}{/if}
<Dialogs />

<style>
  .frame, .pages, .pane { position: absolute; inset: 0; overflow: hidden; }
  .off { visibility: hidden; }
  .start { display: grid; place-content: center; height: 100%; padding: 0 var(--side); text-align: center; }
  .pg { outline: none; }
  /* A page under another stays until the one above has arrived. */
  .left { visibility: hidden; transition: visibility 0s 360ms; }
  .left.still { transition: none; }
  .left:global(.peek) { visibility: visible; transition: none; }
  .bar { display: contents; }
  #strip { position: absolute; left: 0; right: 0; bottom: calc(var(--tabs-h) + var(--safe-b)); z-index: 29; }
  :global(.wr) #strip { bottom: 0; padding-bottom: var(--safe-b); background: var(--bg); }
  :global(.kb) #strip { bottom: 0; padding-bottom: 0; }
  #layers { position: absolute; inset: 0; z-index: 50; pointer-events: none; }
  #layers > :global(*) { pointer-events: auto; }
</style>
