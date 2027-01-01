<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { router, href, navigate } from '../lib/router.svelte';
  import { live, clock, STATE_LABEL } from '../lib/live.svelte';
  import { callOffer, isListening } from '../lib/listening';
  import { prefs } from '../lib/prefs.svelte';
  import { recent, initRecent } from '../lib/meetings.svelte';
  import { recents, initRecentMemos, mergeRecents } from '../lib/recents.svelte';
  import { memoListLabel } from '../lib/memos';
  import { initSaveOnQuit } from '../lib/saveOnQuit';
  import { initProjects } from '../lib/projects.svelte';
  import { markOpened, initOpened } from '../lib/opened.svelte';
  import { initDataDeleted } from '../lib/dataDeleted';
  import { updates, initUpdates, updateBadge } from '../lib/updates.svelte';
  import { api, isTauri } from '../lib/api';
  import { MAIN_SECTIONS, SETTINGS_SECTIONS } from '../lib/sections';
  import { documentTitle, focusView } from '../lib/viewFocus';
  import { clockDuration, relDay } from '../lib/format';
  import { toastError } from '../lib/ui.svelte';
  import { SidebarController, readCollapsed, writeCollapsed, type SidebarState } from '../lib/sidebar';
  import { scrollEdges } from '../lib/scrollEdges';
  import Logo from '../lib/Logo.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import CommandPalette from '../lib/components/CommandPalette.svelte';
  import BulkTagDialog from '../lib/components/BulkTagDialog.svelte';
  import { openContextMenu } from '../lib/contextMenu.svelte';
  import { meetingDialogs, meetingMenu } from '../lib/meetingActions.svelte';
  import { memoMenu } from '../lib/memoActions';
  import ShareDialog from '../lib/components/ShareDialog.svelte';
  import ImportDialog from '../lib/components/ImportDialog.svelte';
  import ProjectImportDialog from '../lib/components/ProjectImportDialog.svelte';
  import ArchiveImportDialog from '../lib/components/ArchiveImportDialog.svelte';
  import PasswordDialog from '../lib/components/PasswordDialog.svelte';
  import ContextDialog from '../lib/components/ContextDialog.svelte';
  import { initStopPrompt, stopDialog, stopNow } from '../lib/stop.svelte';
  import { newNoteClick } from '../lib/newNote.svelte';
  import { initOpenedFiles, openStenoPath } from '../lib/stenoFiles.svelte';
  import { initRecordingDrop, initRecordingImport, recordings } from '../lib/recordingImport.svelte';
  import RecordingImportDialog from '../lib/components/RecordingImportDialog.svelte';
  import TranscriptImportDialog from '../lib/components/TranscriptImportDialog.svelte';
  import TranscriptBatchDialog from '../lib/components/TranscriptBatchDialog.svelte';
  import MemoImportDialog from '../lib/components/MemoImportDialog.svelte';
  import MemoSyncDialog from '../lib/components/MemoSyncDialog.svelte';
  import FolderTree from '../lib/components/FolderTree.svelte';
  import { isGranolaExportPath, isTranscriptPath, openBatchPath, openTranscriptPath } from '../lib/transcriptImport.svelte';
  import Today from './Today.svelte';
  import Meetings from './Meetings.svelte';
  import Live from './Live.svelte';
  import Search from './Search.svelte';
  import Actions from './Actions.svelte';
  import Person from './Person.svelte';
  import Projects from './Projects.svelte';
  import Notes from './Notes.svelte';
  import Settings from './Settings.svelte';
  import { i18n, t, tn } from '../lib/i18n.svelte';
  import { modKey } from '../lib/platform';

  /** The shortcuts' modifier as `aria-keyshortcuts` names it, following `modKey` (⌘ or Ctrl). */
  const ariaMod = modKey === '⌘' ? 'Meta' : 'Control';

  // ---- Sidebar: expanded or collapsed to an icon rail (saved); in a narrow window, the rail and a
  // click-driven overlay ----
  const storage = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();
  const startCollapsed = readCollapsed(storage);
  let sb = $state<SidebarState>({ mode: startCollapsed ? 'collapsed' : 'expanded', peek: 'hidden' });
  const ctl = new SidebarController({
    collapsed: startCollapsed,
    onChange: (st) => (sb = st),
    persist: (v) => writeCollapsed(storage, v),
  });
  // Text zoomed in (⌘+) or a small window: under this width the docked sidebar would squeeze
  // the content, so it is shown as the rail, without changing the saved choice.
  const narrowQuery = typeof window !== 'undefined' && window.matchMedia ? window.matchMedia('(max-width: 820px)') : null;
  function onNarrow() {
    const active = document.activeElement;
    ctl.setNarrow(narrowQuery?.matches ?? false);
    void focusToggleIfHidden(active);
  }
  onNarrow();
  onMount(() => {
    narrowQuery?.addEventListener('change', onNarrow);
    return () => narrowQuery?.removeEventListener('change', onNarrow);
  });
  const collapsed = $derived(sb.mode === 'collapsed');
  /** Narrow window: the full sidebar open over the content. */
  const overlayOpen = $derived(collapsed && sb.peek === 'shown');
  /** Icons only. */
  const rail = $derived(collapsed && !overlayOpen);
  /** The width is changing: the labels are clipped until the transition ends. */
  let resizing = $state(false);
  let shownRail: boolean | undefined;
  $effect(() => {
    const r = rail;
    const animated = !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    if (shownRail !== undefined && r !== shownRail && animated) resizing = true;
    shownRail = r;
  });
  function onnavtransitionend(e: TransitionEvent) {
    if (e.target === navEl && e.propertyName === 'width') resizing = false;
  }

  let navEl: HTMLElement | undefined = $state();
  /** The scrolling list of the sidebar (its height is what the call card and the foot leave over). */
  let listEl: HTMLElement | undefined = $state();
  let sideBtn: HTMLButtonElement | undefined = $state();

  // One toggle button for both modes: it keeps the focus when its label changes. A focused element
  // the rail hides (« Récents », the settings sections) hands the focus to it.
  async function toggle() {
    const active = document.activeElement;
    ctl.toggle();
    await focusToggleIfHidden(active);
  }
  /** After a change of mode: the focused element of the sidebar, if now hidden, hands the focus to
   *  the toggle button instead of dropping it to the page. */
  async function focusToggleIfHidden(active: Element | null) {
    await tick();
    if (active instanceof HTMLElement && navEl?.contains(active) && active.getClientRects().length === 0) sideBtn?.focus();
  }

  // The overlay closes when the focus or the pointer goes to the content (it would hide what is
  // focused or clicked under it, WCAG 2.4.11). A null `relatedTarget` (another app, the window
  // losing focus) keeps it open, and so does the right-click menu of one of its rows.
  function onnavfocusout(e: FocusEvent) {
    const to = e.relatedTarget;
    if (to instanceof Element && to.closest('[data-context-menu]')) return;
    if (overlayOpen && to instanceof Node && !navEl?.contains(to)) ctl.dismiss();
  }
  function oncontentpointerdown() {
    if (overlayOpen) ctl.dismiss();
  }

  function onnavclick(e: MouseEvent) {
    // A link of the overlay, even the current page's: the overlay closes.
    if (overlayOpen && (e.target as HTMLElement).closest('a[href]')) ctl.dismiss();
  }

  /** Escape closes the overlay; the focus, if it was in it, goes back to its button. */
  async function closeOverlay() {
    const active = document.activeElement;
    const inside = !active || active === document.body || !!navEl?.contains(active);
    ctl.dismiss();
    await tick();
    if (inside) sideBtn?.focus();
  }

  // Any navigation closes the overlay.
  $effect(() => {
    void router.route.path;
    void router.route.query.section;
    ctl.dismiss();
  });

  // The settings section in use is in view when the screen opens, and again when the sidebar changes
  // size: the call card above the list comes once the state is read, and the list then gets shorter
  // (issue #1255).
  function revealSettingsSection() {
    if (section !== 'settings') return;
    // Optional call: jsdom has no `scrollIntoView`.
    listEl?.querySelector('.sub .subitem.active')?.scrollIntoView?.({ block: 'nearest' });
  }
  $effect(() => {
    void section;
    void settingsSection;
    void tick().then(revealSettingsSection);
  });
  $effect(() => {
    if (!listEl) return;
    const observer = new ResizeObserver(revealSettingsSection);
    observer.observe(listEl);
    return () => observer.disconnect();
  });

  // ---- Palette de commandes ----
  let paletteOpen = $state(false);
  function openPalette() {
    ctl.dismiss();
    paletteOpen = true;
  }


  const section = $derived(router.route.parts[0] ?? 'today');
  // `trash` is the meetings' trash, not a meeting.
  const currentMeeting = $derived(section === 'meetings' && router.route.parts[1] !== 'trash' ? router.route.parts[1] : undefined);
  const currentNote = $derived(section === 'notes' ? router.route.parts[1] : undefined);
  const recentItems = $derived(mergeRecents(recent.list, recents.memos));
  const settingsSection = $derived(router.route.query.section ?? 'agent');
  const s = $derived(live.s);
  const isLive = $derived(isListening(s));
  const offer = $derived(callOffer(s, prefs.callApps));
  const elapsed = $derived(s.meeting ? clockDuration(Math.max(0, Math.round((clock.now - new Date(s.meeting.started_at).getTime()) / 1000))) : '');

  onMount(() => {
    initRecent();
    initRecentMemos();
    initProjects();
    initOpened();
    // `.steno` files opened from the OS (double-click, "Open with"), also those received at
    // launch, before this screen was ready.
    return initOpenedFiles();
  });
  onMount(() => initDataDeleted());
  onMount(() => initStopPrompt());
  onMount(() => initSaveOnQuit());
  onMount(() => {
    // Recordings and transcripts dropped on the window are imported (the first transcript when several
    // are dropped), a Granola export (`.csv`) opens the batch window; a dropped `.steno` file opens
    // as from the OS.
    const unImport = initRecordingImport();
    const unDrop = initRecordingDrop((paths) => {
      for (const p of paths.filter((x) => /\.(khairan|steno|zip)$/i.test(x))) void openStenoPath(p);
      const transcript = paths.find(isTranscriptPath);
      if (transcript) void openTranscriptPath(transcript);
      const granola = paths.find(isGranolaExportPath);
      if (granola && !transcript) void openBatchPath(granola);
    });
    return () => {
      unImport();
      unDrop();
    };
  });
  $effect(() => {
    if (currentMeeting) markOpened(currentMeeting);
  });

  // ---- Change of screen: the window title names the view, the focus goes to its heading ----
  let viewEl = $state<HTMLElement>();
  $effect(() => {
    document.title = documentTitle(router.route);
  });
  let shownSection: string | undefined;
  $effect(() => {
    const next = section;
    // Not on the first screen: the focus stays where the browser put it.
    if (shownSection !== undefined && next !== shownSection) tick().then(() => focusView(viewEl));
    shownSection = next;
  });

  // ---- Skip links (#1262): past the sidebar, and on the list screens past the list ----
  let mainEl: HTMLElement | undefined = $state();
  const detailOpen = $derived(['meetings', 'notes', 'projects'].includes(section) && !!router.route.parts[1]);
  /** Moves the focus, not the address (the app routes with the hash). The target is focusable only
   *  while it has the focus: `main` focusable for good would take it on any click in the content,
   *  and the keyboard would then no longer scroll the pane clicked. */
  function skipTo(e: MouseEvent, target: HTMLElement | null | undefined) {
    e.preventDefault();
    if (!target) return;
    ctl.dismiss();
    target.tabIndex = -1;
    target.addEventListener('blur', () => target.removeAttribute('tabindex'), { once: true });
    target.focus({ preventScroll: true });
  }

  function onkeydown(e: KeyboardEvent) {
    if (document.querySelector('dialog[open]')) return;
    const mod = (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey;
    if (mod && (e.key === '\\' || e.code === 'Backslash')) {
      e.preventDefault();
      toggle();
    } else if (mod && e.key.toLowerCase() === 'k') {
      // Already handled where it was pressed: ⌘K inserts a link in a note's body.
      if (e.defaultPrevented) return;
      e.preventDefault();
      openPalette();
    } else if (e.key === 'Escape' && overlayOpen && !e.defaultPrevented) {
      void closeOverlay();
    }
  }

  let busy = $state(false);
  async function startStop() {
    busy = true;
    try {
      if (isLive) await stopNow();
      else {
        await api.startMeeting();
        navigate('/live');
      }
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  // ---- Mises à jour : signalées en bas de la barre latérale ----
  initUpdates();
  const badge = $derived(updateBadge(updates.status));
  async function restart() {
    try {
      await api.restartApp();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="shell" class:collapsed>
  {#if isTauri && collapsed}
    <!-- Next to the rail, above the content: the window can be dragged (and zoomed with a
         double-click) from there, the rail's own drag region being under the window buttons. -->
    <div class="rail-drag" data-tauri-drag-region></div>
  {/if}
  <a class="skip" href="#main" onclick={(e) => skipTo(e, mainEl)}>{t('Aller au contenu')}</a>
  {#if detailOpen}
    <a class="skip" href="#detail" onclick={(e) => skipTo(e, viewEl?.querySelector<HTMLElement>('.split > section:not(.listpane)'))}>{t('Aller au détail')}</a>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events (delegated click of the links inside, which fire it with Enter too) -->
  <nav
    class="side"
    class:rail
    class:overlay={overlayOpen}
    class:resizing
    id="sidebar"
    aria-label={t('Navigation principale')}
    bind:this={navEl}
    onclick={onnavclick}
    onfocusout={onnavfocusout}
    ontransitionend={onnavtransitionend}
    ontransitioncancel={onnavtransitionend}
  >
    {#if isTauri}<div class="drag" data-tauri-drag-region></div>{/if}
    <div class="brand">
      <span class="logo"><Logo size={20} /></span>
      <span class="name">Khairan</span>
      <button
        class="collapse"
        bind:this={sideBtn}
        onclick={toggle}
        title={rail ? t('Afficher la barre latérale ({k})', { k: `${modKey}\\` }) : t('Replier la barre latérale ({k})', { k: `${modKey}\\` })}
        aria-label={rail ? t('Afficher la barre latérale') : t('Replier la barre latérale')}
        aria-expanded={!rail}
        aria-controls="sidebar"
      >
        <Icon name="sidebar" size={rail ? 17 : 16} />
      </button>
    </div>

    <button
      class="cmdk"
      onclick={openPalette}
      aria-keyshortcuts={`${ariaMod}+K`}
      aria-label={rail ? t('Rechercher') : undefined}
      title={rail ? t('Rechercher ({k})', { k: `${modKey}K` }) : t('Palette de commandes')}
    >
      <Icon name="search" size={rail ? 17 : 14} />
      <span class="grow">{t('Rechercher…')}</span>
      <kbd>{modKey}K</kbd>
    </button>

    {#if s.meeting && s.state !== 'idle'}
      <a class="live-card" class:rec={s.state === 'listening'} href={href('/live')} title={rail ? `${s.meeting.title ?? t('Réunion sans titre')} (${t(STATE_LABEL[s.state])})` : t('Réunion en cours')}>
        <span class="dot {s.state === 'listening' ? 'live' : s.state}"></span>
        <span class="grow">
          <span class="lc-state">{t(STATE_LABEL[s.state])}{#if s.state !== 'processing'}<span class="tnum">{' · '}{elapsed}</span>{/if}</span>
          <span class="lc-title ellipsis">{s.meeting.title ?? t('Réunion sans titre')}</span>
        </span>
      </a>
    {:else if offer}
      <a class="live-card offer" href={href('/live')} title={t('{label}. Khairan n’écoute pas encore.', { label: offer.label })}>
        <span class="lc-ic"><Icon name="phone" size={14} /></span>
        <span class="grow">
          <span class="lc-state">{offer.heading}</span>
          <span class="lc-title ellipsis">{offer.title}</span>
        </span>
      </a>
    {/if}

    <div class="nav scroll" bind:this={listEl} use:scrollEdges>
      <a class="item new-note" href={href('/notes/new')} onclick={newNoteClick} aria-keyshortcuts={`${ariaMod}+N`} title={rail ? `${t('Nouvelle note')} (${modKey}N)` : `${modKey}N`}>
        <Icon name="plus" size={17} />
        <span class="grow ellipsis">{t('Nouvelle note')}</span>
        <span class="kbd-hint" aria-hidden="true">{modKey}N</span>
      </a>

      {#each MAIN_SECTIONS as item, i (item.id)}
        <a
          class="item"
          class:active={section === item.id}
          href={href(item.path)}
          aria-current={section === item.id ? 'page' : undefined}
          aria-keyshortcuts={`${ariaMod}+${i + 1}`}
          title={rail ? `${t(item.label)} (${modKey}${i + 1})` : `${modKey}${i + 1}`}
        >
          <Icon name={item.icon} size={17} />
          <span class="grow ellipsis">{t(item.label)}</span>
          {#if item.id === 'live' && s.state === 'listening'}<span class="dot live small-dot" aria-hidden="true"></span><span class="sr-only">{t('Écoute en cours')}</span>{/if}
          {#if item.id === 'live' && s.pending_requests > 0}<span class="count" aria-hidden="true">{s.pending_requests}</span><span class="sr-only">{tn(s.pending_requests, '{n} demande en cours', '{n} demandes en cours')}</span>{/if}
          {#if !(item.id === 'live' && (s.state === 'listening' || s.pending_requests > 0))}<span class="kbd-hint" aria-hidden="true">{modKey}{i + 1}</span>{/if}
        </a>

        {#if item.id === 'notes' && section === 'notes' && !rail}
          <FolderTree />
        {/if}

        {#if item.id === 'settings' && section === 'settings'}
          <ul class="sub" aria-label={t('Sections des réglages')}>
            {#each SETTINGS_SECTIONS as sec (sec.id)}
              <li>
                <a class="subitem" class:active={settingsSection === sec.id} href={href(`/settings?section=${sec.id}`)} aria-current={settingsSection === sec.id ? 'page' : undefined}>
                  <span class="grow ellipsis">{t(sec.label)}</span>
                </a>
              </li>
            {/each}
          </ul>
        {/if}
      {/each}

      {#if recentItems.length}
        <p class="side-label" aria-hidden="true">{t('Récents')}</p>
        <ul class="recents" aria-label={t('Récents')}>
          {#each recentItems as it (it.kind === 'meeting' ? `m${it.meeting.id}` : `n${it.memo.id}`)}
            <li>
              {#if it.kind === 'meeting'}
                {@const m = it.meeting}
                <a class="subitem" class:active={currentMeeting === m.id} href={href(`/meetings/${m.id}`)} aria-current={currentMeeting === m.id ? 'page' : undefined} oncontextmenu={(e) => openContextMenu(e, t('Actions sur « {name} »', { name: m.title ?? t('Sans titre') }), meetingMenu(m))}>
                  <span class="kind" role="img" aria-label={t('Réunion')}><Icon name="meetings" size={12} /></span>
                  <span class="grow ellipsis">{m.title ?? t('Sans titre')}</span>
                  {#if m.status === 'live'}<span class="dot live small-dot" aria-hidden="true"></span><span class="sr-only">{t('Réunion en cours')}</span>{:else}<span class="when tnum">{relDay(m.started_at)}</span>{/if}
                </a>
              {:else}
                {@const n = it.memo}
                <a class="subitem" class:active={currentNote === String(n.id)} href={href(`/notes/${n.id}`)} aria-current={currentNote === String(n.id) ? 'page' : undefined} oncontextmenu={(e) => openContextMenu(e, t('Actions sur « {name} »', { name: memoListLabel(n, i18n.lang) }), memoMenu(n))}>
                  <span class="kind" role="img" aria-label={t('Note')}><Icon name="notes" size={12} /></span>
                  <span class="grow ellipsis">{memoListLabel(n, i18n.lang)}</span>
                  {#if n.confidential}<span class="kind" role="img" aria-label={t('Confidentielle')}><Icon name="lock" size={11} /></span>{/if}
                  <span class="when tnum">{relDay(n.updated_at)}</span>
                </a>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="foot">
      {#if badge}
        {#if badge.kind === 'installed'}
          <button class="upd installed" onclick={restart} title={t('Redémarrer Khairan pour utiliser la nouvelle version')}><Icon name="refresh" size={13} /><span class="ellipsis">{badge.label}</span></button>
        {:else}
          <a class="upd {badge.kind}" href={href('/settings?section=updates')} title={rail ? badge.label : undefined}>
            {#if badge.kind === 'installing'}<span class="spin" aria-hidden="true"></span>{:else}<Icon name="download" size={13} />{/if}
            <span class="ellipsis">{badge.label}</span>
          </a>
        {/if}
      {/if}
      <button class="start" class:stop={isLive} onclick={startStop} disabled={busy || s.state === 'processing'} title={isLive ? t('Arrêter l’écoute') : t('Démarrer l’écoute')} aria-label={isLive ? t('Arrêter l’écoute') : t('Démarrer l’écoute')}>
        {#if isLive}<span class="stopsq" aria-hidden="true"></span>{:else}<Icon name="play" size={14} stroke={2} />{/if}
        <span class="start-label">{isLive ? t('Arrêter l’écoute') : t('Démarrer l’écoute')}</span>
      </button>
    </div>
  </nav>

  <main class="content" id="main" bind:this={mainEl} onpointerdown={oncontentpointerdown}>
    {#key section}
      <div class="view" bind:this={viewEl}>
        {#if section === 'live'}
          <Live />
        {:else if section === 'search'}
          <Search />
        {:else if section === 'actions'}
          <Actions />
        {:else if section === 'people'}
          {#key router.route.parts[1]}<Person personKey={router.route.parts[1] ?? ''} />{/key}
        {:else if section === 'notes'}
          <Notes />
        {:else if section === 'projects'}
          <Projects />
        {:else if section === 'settings'}
          <Settings />
        {:else if section === 'meetings'}
          <Meetings />
        {:else}
          <Today />
        {/if}
      </div>
    {/key}
  </main>
</div>

<CommandPalette bind:open={paletteOpen} sidebarCollapsed={collapsed} ontogglesidebar={toggle} />
<BulkTagDialog bind:request={meetingDialogs.tagging} />
<ShareDialog />
<ImportDialog />
<RecordingImportDialog />
<TranscriptImportDialog />
<TranscriptBatchDialog />
<MemoImportDialog />
<MemoSyncDialog />
{#if recordings.dragging}
  <div class="dropzone" aria-hidden="true"><p>{t('Déposez un enregistrement audio ou vidéo, une transcription ou un export Granola, pour l’importer')}</p></div>
{/if}
<ProjectImportDialog />
<ArchiveImportDialog />
<PasswordDialog />
{#key stopDialog.meetingId}
  {#if stopDialog.meetingId}
    <ContextDialog meetingId={stopDialog.meetingId} mode="ended" bind:open={stopDialog.open} />
  {/if}
{/key}

<style>
  .dropzone { position: fixed; inset: 10px; z-index: 50; display: grid; place-items: center; border: 2px dashed var(--accent); border-radius: 16px; background: var(--surface); pointer-events: none; }
  .dropzone p { font-weight: 600; color: var(--accent); }
  .shell {
    --side-w: 240px;
    /* Collapsed: the icon rail. */
    --rail-w: 56px;
    /* Top of the content pane next to the rail: under the window buttons on macOS (Tauri), which
       are wider than the rail. */
    --rail-top: 8px;
    /* Height of the drag strip above the sidebar. */
    --titlebar: 22px;
    --slide: 200ms;
    position: relative;
    height: 100%;
    background: var(--side-bg);
    isolation: isolate;
    overflow: hidden;
  }
  /* macOS: clear of the window buttons, which keep their size in screen pixels while the page
     zooms (⌘− / ⌘+), so these offsets are divided by the page zoom (`lib/pageZoom.ts`). */
  :global(html.native-vibrancy) .shell { --rail-top: calc(30px / var(--page-zoom, 1)); --titlebar: calc(22px / var(--page-zoom, 1)); }
  :global(html.title-bar-above) .shell { --titlebar: 0px; }
  /* Grain imperceptible sur la grande surface sombre. */
  .shell::before {
    content: '';
    position: absolute;
    inset: 0;
    background-image: var(--noise);
    opacity: var(--noise-opacity);
    pointer-events: none;
    z-index: -1;
  }

  /* Skip links: on screen only when focused, above the sidebar (and its narrow-window overlay),
     under the window buttons on macOS (`--rail-top`). */
  .skip {
    position: absolute;
    z-index: 30;
    top: var(--rail-top);
    left: 8px;
    padding: 8px 14px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
    font-weight: 600;
    text-decoration: none;
    white-space: nowrap;
  }
  .skip:not(:focus) { width: 1px; height: 1px; padding: 0; border: 0; overflow: hidden; clip-path: inset(50%); }

  /* ---------- Barre latérale ---------- */
  .side {
    position: absolute;
    z-index: 20;
    top: 0;
    left: 0;
    bottom: 0;
    width: var(--side-w);
    display: flex;
    flex-direction: column;
    min-width: 0;
    color: var(--side-text);
    padding: 0 10px 12px;
    border-radius: 0;
    background-color: transparent;
    transition: width var(--slide) var(--ease-out);
  }
  /* Narrow window: the full sidebar over the content, until closed. */
  .side.overlay {
    top: 8px;
    left: 8px;
    bottom: 8px;
    border-radius: 14px;
    background-color: var(--peek-bg);
    box-shadow: var(--peek-shadow);
    -webkit-backdrop-filter: blur(24px) saturate(170%);
    backdrop-filter: blur(24px) saturate(170%);
    animation: overlay-in var(--slide) var(--ease-out);
  }
  .side.overlay::after {
    /* Liseré lumineux du verre */
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.06);
    pointer-events: none;
  }
  @keyframes overlay-in { from { opacity: 0; transform: translateX(-12px); } }

  .drag { height: var(--titlebar); flex: none; }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 50px;
    padding: 0 2px 0 8px;
    flex: none;
  }
  .logo { color: #eef0f6; display: flex; filter: drop-shadow(0 1px 6px color-mix(in srgb, var(--side-accent) 25%, transparent)); }
  .name { font: 600 15px/1 var(--font-display); letter-spacing: -0.01em; flex: 1; color: #f3f4f8; }
  .collapse {
    border: 0;
    background: transparent;
    color: var(--side-text-3);
    width: 28px;
    height: 28px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: none;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease), transform var(--t-fast) var(--ease);
  }
  .collapse:hover { background: var(--side-hover); color: var(--side-text); }
  .collapse:active { transform: scale(0.94); background: var(--side-active); }

  .cmdk {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    margin: 0 0 12px;
    padding: 0 6px 0 10px;
    border: 0;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.055);
    box-shadow: inset 0 0 0 1px var(--side-line), inset 0 1px 0 rgba(255, 255, 255, 0.03);
    color: var(--side-text-2);
    font: inherit;
    text-align: left;
    flex: none;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease), box-shadow var(--t-fast) var(--ease);
  }
  .cmdk:hover { background: rgba(255, 255, 255, 0.085); color: var(--side-text); }
  .cmdk:active { background: rgba(255, 255, 255, 0.11); }
  .cmdk :global(.icon) { opacity: 0.8; }
  .cmdk kbd {
    background: rgba(255, 255, 255, 0.07);
    border-color: rgba(255, 255, 255, 0.1);
    color: var(--side-text-2);
    font-family: var(--font);
    font-size: var(--fs-micro);
    height: 20px;
    padding: 0 6px;
    border-bottom-width: 1px;
  }

  .live-card {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0 0 12px;
    padding: 9px 11px;
    border-radius: 11px;
    background: rgba(255, 255, 255, 0.05);
    box-shadow: inset 0 0 0 1px var(--side-line);
    color: inherit;
    text-decoration: none;
    min-width: 0;
    flex: none;
    animation: appear var(--t) var(--ease);
    transition: background var(--t-fast) var(--ease);
  }
  .live-card:hover { background: rgba(255, 255, 255, 0.08); }
  .live-card.rec { background: linear-gradient(180deg, rgba(255, 99, 105, 0.14), rgba(255, 99, 105, 0.06)); box-shadow: inset 0 0 0 1px rgba(255, 99, 105, 0.24), 0 6px 20px -8px rgba(255, 99, 105, 0.35); }
  .live-card.rec .dot.live { background: #ff6b70; }
  .live-card.rec .dot.live::after { background: #ff6b70; }
  .lc-state { display: block; font-size: var(--fs-micro); font-weight: 600; color: var(--side-text-2); letter-spacing: 0.02em; }
  .live-card.rec .lc-state { color: #ffb1b4; }
  .lc-title { display: block; font-size: 13px; font-weight: 500; color: #f3f4f8; margin-top: 1px; }
  .lc-ic { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; flex: none; background: color-mix(in srgb, var(--side-accent) 16%, transparent); color: var(--side-accent); }
  .live-card.offer { background: linear-gradient(180deg, color-mix(in srgb, var(--side-accent) 14%, transparent), color-mix(in srgb, var(--side-accent) 6%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--side-accent) 24%, transparent); }
  .live-card.offer:hover { background: color-mix(in srgb, var(--side-accent) 17%, transparent); }
  .live-card.offer .lc-state { color: color-mix(in srgb, var(--side-accent) 50%, var(--side-accent-text)); }

  .nav { flex: 1; display: flex; flex-direction: column; gap: 2px; margin: 0 -4px; padding: 0 4px; }
  /* Where more of the list lies beyond an edge (`use:scrollEdges` sets the attributes at run time,
     so they are `:global`: Svelte would drop selectors it does not see in the markup), that edge fades. */
  .nav:global([data-more-above]) { --fade-top: transparent; }
  .nav:global([data-more-below]) { --fade-bottom: transparent; }
  .nav:global([data-more-above]),
  .nav:global([data-more-below]) {
    -webkit-mask-image: linear-gradient(to bottom, var(--fade-top, #000), #000 28px, #000 calc(100% - 28px), var(--fade-bottom, #000));
    mask-image: linear-gradient(to bottom, var(--fade-top, #000), #000 28px, #000 calc(100% - 28px), var(--fade-bottom, #000));
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    color: var(--side-text);
    text-decoration: none;
    font-weight: 500;
    position: relative;
    flex: none;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease), transform var(--t-fast) var(--ease);
  }
  .item :global(.icon) { opacity: 0.66; transition: opacity var(--t-fast) var(--ease), color var(--t-fast) var(--ease); }
  .item:hover { background: var(--side-hover); }
  .item:active { background: var(--side-active); }
  .item:hover :global(.icon) { opacity: 0.9; }
  .item.active {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.115), rgba(255, 255, 255, 0.085));
    color: #fff;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.05), inset 0 1px 0 rgba(255, 255, 255, 0.05), 0 1px 2px rgba(0, 0, 0, 0.2);
  }
  .item.active :global(.icon) { opacity: 1; color: var(--side-accent); }
  .item.new-note, .item.new-note :global(.icon) { color: var(--side-accent); opacity: 1; font-weight: 600; }
  .item.new-note .kbd-hint { color: var(--side-text); }
  .kbd-hint { font-size: var(--fs-micro); color: var(--side-text); opacity: 0; transition: opacity var(--t-fast) var(--ease); font-variant-numeric: tabular-nums; }
  .item:hover .kbd-hint { opacity: 1; }
  .item:focus-visible, .subitem:focus-visible, .collapse:focus-visible, .live-card:focus-visible, .start:focus-visible, .cmdk:focus-visible {
    outline: 2px solid var(--side-accent);
    outline-offset: 1px;
  }
  .small-dot { width: 7px; height: 7px; }
  .count {
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--side-accent) 22%, transparent);
    color: var(--side-accent-text);
    font-size: var(--fs-micro);
    font-weight: 600;
    display: grid;
    place-items: center;
    font-variant-numeric: tabular-nums;
  }

  .sub { list-style: none; margin: 2px 0 6px 19px; padding: 0 0 0 10px; border-left: 1px solid var(--side-line); }
  /* Brought into view, the section in use stops clear of the faded edges of the list (#1255). */
  .sub .subitem { scroll-margin-block: 32px; }
  .side-label {
    margin: 20px 10px 6px;
    font-size: var(--fs-micro);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--side-text-2);
  }
  .recents { list-style: none; margin: 0; padding: 0; }
  .recents .subitem { padding: 0 10px; height: 30px; }
  .subitem {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 9px;
    border-radius: 7px;
    color: var(--side-text-2);
    text-decoration: none;
    font-size: 12.5px;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .subitem:hover { background: var(--side-hover); color: var(--side-text); }
  .subitem.active { color: #fff; background: rgba(255, 255, 255, 0.08); }
  .kind { display: inline-flex; flex: none; color: var(--side-text-2); }
  .when { font-size: var(--fs-micro); color: var(--side-text-2); flex: none; }

  .foot { flex: none; padding-top: 12px; display: flex; flex-direction: column; gap: 8px; }
  .upd {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 7px 10px;
    border-radius: 9px;
    font-size: var(--fs-meta);
    font-weight: 550;
    cursor: pointer;
    color: var(--side-accent-text);
    background: color-mix(in srgb, var(--side-accent-strong) 16%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--side-accent-strong) 30%, transparent);
  }
  .upd:hover { background: color-mix(in srgb, var(--side-accent-strong) 24%, transparent); }
  .upd:focus-visible { outline: 2px solid var(--focus); }
  .upd.installed { color: #d9f7e4; background: rgba(52, 199, 120, 0.18); box-shadow: inset 0 0 0 1px rgba(52, 199, 120, 0.35); }
  @keyframes spin { to { transform: rotate(360deg); } }
  .upd .spin { width: 11px; height: 11px; border: 1.5px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin 0.8s linear infinite; flex: none; }

  /* « Démarrer l'écoute » : l'action principale, bien visible quand rien n'écoute. */
  .start {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    border-radius: 10px;
    border: 0;
    background: linear-gradient(180deg, var(--start-1), var(--start-2));
    color: #fff;
    font: inherit;
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.3), 0 6px 18px -4px color-mix(in srgb, var(--start-2) 55%, transparent), inset 0 1px 0 rgba(255, 255, 255, 0.2);
    transition: background var(--t-fast) var(--ease), transform var(--t-fast) var(--ease);
  }
  /* White label at 4.5:1 or more on every part of the gradient (WCAG 1.4.3, #273): hover and press
     darken the background; a brightness filter would lighten it, or dim the label too. */
  .start:hover:not(:disabled) { background: linear-gradient(180deg, var(--start-hover-1), var(--start-hover-2)); }
  .start:active:not(:disabled) { transform: scale(0.985); }
  .start:not(.stop):active:not(:disabled) { background: linear-gradient(180deg, var(--start-active-1), var(--start-active-2)); }
  .start.stop {
    background: rgba(255, 99, 105, 0.1);
    color: #ffb1b4;
    box-shadow: inset 0 0 0 1px rgba(255, 99, 105, 0.4);
    font-weight: 500;
  }
  .start.stop:hover:not(:disabled) { background: rgba(255, 99, 105, 0.17); }
  .stopsq { width: 10px; height: 10px; border-radius: 2.5px; background: currentColor; }
  .start:disabled { opacity: 0.5; }

  /* ---------- Collapsed: icon rail ---------- */
  /* The labels are clipped while the width changes (only then: expanded, the glow of « Démarrer
     l’écoute » and of the live card goes past the sidebar's padding). */
  .side.rail, .side.resizing { overflow: clip; }
  .side.rail { width: var(--rail-w); padding: 0 8px 12px; }
  /* The sections scroll vertically without a scrollbar: a 10 px one would leave less than an
     icon's width and scroll the rail sideways. The wheel and the focus still scroll it. */
  .rail .nav { overflow-x: hidden; scrollbar-width: none; }
  .rail .nav::-webkit-scrollbar { display: none; }
  .rail .logo, .rail .name, .rail kbd, .rail .kbd-hint, .rail .side-label, .rail .recents, .rail .sub { display: none; }
  /* The labels still name the links and buttons for screen readers. */
  .rail .grow, .rail .upd .ellipsis, .rail .start .start-label {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
  }
  .rail .brand { justify-content: center; padding: 0; }
  .rail .collapse { width: 40px; height: 36px; }
  .rail .cmdk, .rail .live-card, .rail .item, .rail .upd, .rail .start {
    justify-content: center;
    width: 40px;
    height: 36px;
    padding: 0;
    gap: 0;
  }
  .rail .cmdk { color: var(--side-text); }
  .rail .cmdk :global(.icon) { opacity: 0.66; }
  .rail .live-card { margin: 0 0 8px; }
  .rail .lc-ic { width: 24px; height: 24px; }
  /* Listening dot and pending requests count: small badges on the « En direct » icon. */
  .rail .item .small-dot { position: absolute; top: 7px; right: 8px; }
  .rail .item .count { position: absolute; top: 2px; right: 0; min-width: 16px; height: 16px; padding: 0 4px; font-size: var(--fs-micro); }
  .rail .foot { align-items: center; }

  .rail-drag { position: absolute; z-index: 2; top: 0; left: var(--rail-w); right: 0; height: var(--rail-top); }

  /* ---------- Contenu ---------- */
  .content {
    position: absolute;
    z-index: 1;
    top: 8px;
    right: 8px;
    bottom: 8px;
    left: var(--side-w);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
    border-radius: 12px;
    box-shadow: var(--content-ring);
    isolation: isolate;
    view-transition-name: content;
    transition: left var(--slide) var(--ease-out), top var(--slide) var(--ease-out);
  }
  .collapsed .content { left: var(--rail-w); top: var(--rail-top); }
  /* Focused by a skip link: the ring inside, the shell clips what is outside. */
  .content:focus-visible { outline-offset: -2px; border-radius: 12px; }
  .view :global(.split > section:focus-visible) { outline-offset: -2px; border-radius: 0; }
  .view { height: 100%; }
  /* Sans View Transitions : simple fondu au changement de section. */
  :global(html:not(.vt)) .view { animation: view-in 180ms var(--ease-out) both; }
  @keyframes view-in { from { opacity: 0; transform: translateY(4px); } }

  /* ---------- Narrow window (text zoomed in) ----------
     The screens stack their panes (their own `max-width: 680px` blocks); what still does not fit
     scrolls instead of being cut off. */
  @media (max-width: 680px) {
    .content { overflow: auto; }
  }
</style>
