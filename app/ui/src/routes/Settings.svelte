<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { api, isTauri, onEvent, openExternal } from '../lib/api';
  import { Autosave, provideAutosave } from './settings/autosave.svelte';
  import { SHOWN_BESIDE } from './settings/FieldError.svelte';
  import { router, setLeaveGuard, setQuery } from '../lib/router.svelte';
  import { SETTINGS_SECTIONS } from '../lib/sections';
  import { confirmDialog, toastError } from '../lib/ui.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import AgentSection from './settings/AgentSection.svelte';
  import ReposSection from './settings/ReposSection.svelte';
  import ConnectorsSection from './settings/ConnectorsSection.svelte';
  import CorrelationSection from './settings/CorrelationSection.svelte';
  import VoiceSection from './settings/VoiceSection.svelte';
  import AudioSection from './settings/AudioSection.svelte';
  import PrivacySection from './settings/PrivacySection.svelte';
  import Permissions from '../lib/components/Permissions.svelte';
  import CalendarSources from '../lib/components/CalendarSources.svelte';
  import ProfileSection from './settings/ProfileSection.svelte';
  import ReportsSection from './settings/ReportsSection.svelte';
  import UpdatesSection from './settings/UpdatesSection.svelte';
  import ImportSection from './settings/ImportSection.svelte';
  import SyncSection from './settings/SyncSection.svelte';
  import HelpSection from './settings/HelpSection.svelte';
  import SearchField from './settings/SearchField.svelte';
  import SearchResults from './settings/SearchResults.svelte';
  import { SettingsSearch } from './settings/search.svelte';
  import { reveal } from './settings/reveal';
  import { version } from '../../package.json';
  const SITE = 'https://khairan.app';
  import { t } from '../lib/i18n.svelte';
  import { isLinux, isWindows } from '../lib/platform';
  import DesktopShortcuts from '../lib/components/DesktopShortcuts.svelte';

  const autosave = new Autosave();
  provideAutosave(autosave);

  const section = $derived(SETTINGS_SECTIONS.find((s) => s.id === router.route.query.section) ?? SETTINGS_SECTIONS[0]);
  /** Refused values without a place beside their field, and the section of the first one. */
  const elsewhere = $derived(Object.entries(autosave.refused).filter(([path]) => !SHOWN_BESIDE.test(path)));
  const refusedPath = $derived(Object.keys(autosave.refused)[0]);

  onMount(async () => {
    try {
      await autosave.load();
    } catch (e) {
      toastError(e);
    }
  });
  onDestroy(() => autosave.destroy());
  onMount(() => onEvent('steno://settings', (s) => autosave.external(s)));
  // Closing the window only hides it, and the app destroys a window left hidden: it keeps this one
  // while there is something not saved yet (neither the leave guard nor `beforeunload` runs then).
  $effect(() => {
    if (!autosave.unsaved) return;
    api.setUnsavedChanges(true).catch(() => {});
    return () => void api.setUnsavedChanges(false).catch(() => {});
  });
  const search = new SettingsSearch();
  let content: HTMLElement | undefined = $state();
  // The results show from the top; leaving them gives the section back its place.
  let scroller: HTMLElement | undefined = $state();
  let place: { section: string; top: number } | null = null;
  $effect.pre(() => {
    if (search.on) untrack(() => (place ??= { section: section.id, top: scroller?.scrollTop ?? 0 }));
  });
  $effect(() => {
    const on = search.on;
    untrack(() => {
      if (!scroller) return;
      if (on) scroller.scrollTop = 0;
      else if (place) {
        if (place.section === section.id) scroller.scrollTop = place.top;
        place = null;
      }
    });
  });
  // A setting chosen in the search or in ⌘K (#1320): reached once its section is on screen.
  $effect(() => {
    const id = router.route.query.setting;
    if (!id || !autosave.draft) return;
    untrack(() => {
      search.query = '';
      setQuery({ setting: null });
      void reveal(() => content, id);
    });
  });
  // Changing section leaves the field being typed in.
  let shownSection = '';
  $effect(() => {
    const id = section.id;
    if (shownSection && shownSection !== id)
      untrack(() => {
        autosave.left();
        search.query = '';
      });
    shownSection = id;
  });
  onMount(() => setLeaveGuard((next) => next.parts[0] === 'settings' || autosave.idle || leave()));

  const SECTION_OF: Record<string, string> = { agent: 'agent', voice: 'voice', audio: 'audio', correlation: 'correlation', privacy: 'privacy', profile: 'profile', report: 'reports', updates: 'updates' };
  function goToRefused() {
    search.query = '';
    setQuery({ section: SECTION_OF[refusedPath.split('.')[0]] });
  }

  /** Leaving the screen: what is pending is saved first; what cannot be is asked about, once. */
  async function leave(): Promise<boolean> {
    await autosave.commit();
    if (!autosave.unsaved) return true;
    const reason = autosave.failed ?? Object.values(autosave.refused)[0]?.message;
    const drop = await confirmDialog({
      title: t('Cette valeur n’est pas enregistrée'),
      message: [reason, t('Annulez pour y revenir, ou abandonnez-la.')].filter(Boolean).join(' — '),
      confirm: t('Abandonner la valeur'),
    });
    if (drop) autosave.drop();
    else if (refusedPath) goToRefused();
    return drop;
  }

  /** Keys in a text, a number or a slider: saved after a pause, and the field is not rewritten. */
  const typedIn = (el: EventTarget | null): el is HTMLInputElement | HTMLTextAreaElement =>
    el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !['checkbox', 'radio', 'file'].includes(el.type));

  /**
   * What the fields of all the sections report: what is typed, left or confirmed with Enter.
   * Native listeners: Svelte's capture attributes would skip the delegated handlers below them.
   */
  function fields(node: HTMLElement) {
    const off = new AbortController();
    const on = <K extends keyof HTMLElementEventMap>(name: K, run: (e: HTMLElementEventMap[K]) => void) =>
      node.addEventListener(name, run, { capture: true, signal: off.signal });
    on('input', (e) => typedIn(e.target) && autosave.typed(e.target));
    on('click', (e) => autosave.elsewhere(e.target));
    on('change', (e) => {
      if (e.target instanceof Element) autosave.emptied(e.target, true);
      // A slider let go: nothing more is coming.
      if (typedIn(e.target) && e.target.type === 'range') void autosave.commit();
      else autosave.elsewhere(e.target);
    });
    on('focusout', (e) => {
      const field = e.target;
      if (!typedIn(field)) return;
      // Once the focus has moved. A window that lost it leaves it on the field.
      setTimeout(() => {
        if (document.activeElement === field && field.isConnected) void autosave.flush();
        else autosave.left();
      }, 0);
    });
    on('keydown', (e) => {
      if (!typedIn(e.target) || e.isComposing) return;
      // After the field's own handler (a word added to a list).
      if (e.key === 'Enter' && !(e.target instanceof HTMLTextAreaElement)) setTimeout(() => void autosave.commit(), 0);
      if (e.key === 'Escape' && e.target.dataset.commit === 'leave') autosave.restore();
    });
    return () => off.abort();
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void autosave.retry();
    }
  }

  const onhidden = () => {
    if (document.visibilityState === 'hidden') void autosave.flush();
  };

  /** In a browser (HTTP backend), closing or reloading the page with something not saved asks first. */
  function onbeforeunload(e: BeforeUnloadEvent) {
    void autosave.flush();
    if (autosave.unsaved && !isTauri) e.preventDefault();
  }
</script>

<svelte:window {onkeydown} {onbeforeunload} onpagehide={() => void autosave.flush()} />
<svelte:document onvisibilitychange={onhidden} />

<div class="settings">
  <header class="shead row">
    <span class="sic"><Icon name={section.icon} size={18} /></span>
    <h1 class="grow">{t(('title' in section && section.title) || section.label)}</h1>
    <SearchField {search} />
    <select class="input secsel" value={section.id} onchange={(e) => setQuery({ section: e.currentTarget.value })} aria-label={t('Section des réglages')}>
      {#each SETTINGS_SECTIONS as s (s.id)}<option value={s.id}>{t(s.label)}</option>{/each}
    </select>
    <span class="saved small" role="status" data-save-status>
      {#if autosave.status === 'saving'}{t('Enregistrement…')}{:else if autosave.status === 'saved'}<Icon name="check" size={13} stroke={2} />{t('Enregistré')}{/if}
    </span>
    {#if refusedPath}
      <button class="unsaved small" type="button" onclick={goToRefused}><span class="udot" aria-hidden="true"></span>{t('Une valeur n’est pas enregistrée')}</button>
    {/if}
  </header>
  {#if autosave.failed}
    <div class="notice small row" role="alert" data-save-failed>
      <span class="grow">{t('Non enregistré : {reason}', { reason: autosave.failed })}</span>
      <button class="btn" onclick={() => autosave.retry()}>{t('Réessayer')}</button>
    </div>
  {/if}
  {#each elsewhere as [path, r] (path)}
    <div class="notice small" role="alert" data-field-error={path}>{t('Non enregistré : {reason}', { reason: r.message })}</div>
  {/each}

  <div class="sbody scroll" bind:this={scroller} {@attach fields}>
    <div class="inner">
      {#if search.on}<SearchResults {search} />{/if}
      <!-- Only out of sight during a search: « Échap » brings it back as it was. -->
      <div data-section-content bind:this={content} hidden={search.on}>
      {#if autosave.draft}
        {#if section.id === 'agent'}<AgentSection bind:settings={autosave.draft} />
        {:else if section.id === 'repos'}<ReposSection />
        {:else if section.id === 'connectors'}<ConnectorsSection provider={autosave.draft.agent.provider} />
        {:else if section.id === 'correlation'}<CorrelationSection bind:settings={autosave.draft} />
        {:else if section.id === 'voice'}<VoiceSection bind:settings={autosave.draft} ensureSaved={() => autosave.commit()} />
        {:else if section.id === 'audio'}<AudioSection bind:settings={autosave.draft} />
        {:else if section.id === 'permissions'}
          <section class="perm-sec">
            {#if isLinux}
              <p class="muted">{t('Serveur son et capture audio. Sous Linux, aucune autorisation n’est à accorder.')}</p>
              <Permissions />
              <DesktopShortcuts shortcuts={autosave.draft.audio.shortcuts} always />
              <CalendarSources />
            {:else if isWindows}
              <p class="muted">{t('Accès au micro et capture du son des apps. Sous Windows, seul le micro demande une autorisation, dans les Paramètres Windows.')}</p>
              <Permissions />
              <CalendarSources />
            {:else}
              <p class="muted">{t('Droits accordés à Khairan par macOS. Un droit refusé ne peut être rétabli que dans les Réglages Système.')}</p>
              <Permissions />
            {/if}
          </section>
        {:else if section.id === 'reports'}<ReportsSection bind:settings={autosave.draft} />
        {:else if section.id === 'updates'}<UpdatesSection bind:settings={autosave.draft} />
        {:else if section.id === 'privacy'}<PrivacySection bind:settings={autosave.draft} />
        {:else if section.id === 'profile'}<ProfileSection bind:settings={autosave.draft} />
        {:else if section.id === 'notes-sync'}<SyncSection />
        {:else if section.id === 'help'}<HelpSection settings={autosave.draft} />
        {:else}<ImportSection onimported={(r) => autosave.replace(r)} dirty={autosave.unsaved} />{/if}
      {:else}
        <div class="skel" aria-hidden="true">
          {#each [0, 1, 2] as k (k)}<div class="sk-row"><span class="skeleton" style="width: 30%"></span><span class="skeleton" style="width: {60 - k * 12}%"></span></div>{/each}
        </div>
      {/if}
      </div>
      <p class="credit">
        Khairan {version} ·
        <a href={SITE} onclick={(e) => { e.preventDefault(); openExternal(SITE); }} title={t('Site de Khairan')}>khairan.app</a>
      </p>
    </div>
  </div>
</div>

<style>
  .settings { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .shead { gap: 12px; padding: 18px 40px 16px; border-bottom: 1px solid var(--line); background: var(--bg); flex: none; min-height: 68px; }
  .shead h1 { font-size: var(--fs-h2); }
  .sic { width: 32px; height: 32px; border-radius: 9px; display: grid; place-items: center; background: var(--side-bg); color: #e6e9ff; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.18), inset 0 0 0 1px rgba(255, 255, 255, 0.06); flex: none; }
  .secsel { width: auto; height: 28px; font-size: 12.5px; display: none; }
  :global(.shell.collapsed) .secsel { display: block; }
  /* Narrow window: no room for the title, which the choice of the section says already. Still read aloud, as a title. */
  @media (max-width: 760px) {
    .shead h1 { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
    .secsel { margin-left: auto; }
  }
  .saved { display: inline-flex; align-items: center; gap: 5px; color: var(--text-3); white-space: nowrap; }
  .unsaved { display: inline-flex; align-items: center; gap: 7px; min-height: 28px; padding: 0 4px; border: 0; background: none; font: inherit; color: var(--warn); font-weight: 500; cursor: default; animation: appear var(--t) var(--ease); }
  .notice { gap: 12px; padding: 8px 40px; border-bottom: 1px solid var(--line); background: var(--accent-soft); color: var(--text-2); flex: none; }
  .udot { width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
  .sbody { flex: 1; min-height: 0; }
  /* The setting just found, marked for a moment (`reveal.ts`). */
  .sbody :global([data-found]) { outline: 2px solid var(--focus); outline-offset: 2px; }
  @media (prefers-reduced-motion: no-preference) {
    .sbody :global([data-found]) { animation: found 2s var(--ease); }
  }
  @keyframes found { 0%, 70% { outline-color: var(--focus); } 100% { outline-color: transparent; } }
  .inner { max-width: 880px; padding: 4px 40px 64px; }
  .perm-sec { display: flex; flex-direction: column; gap: 14px; margin-top: 20px; }
  .credit { margin-top: 40px; text-align: center; font-size: var(--fs-micro); color: var(--text-3); letter-spacing: 0.01em; }
  .credit a { color: inherit; text-decoration: underline; text-underline-offset: 2px; }
  .credit a:hover { color: var(--text-2); }
  .skel { margin-top: 20px; padding: 20px; border-radius: var(--radius-lg); background: var(--surface); border: 1px solid var(--line); display: flex; flex-direction: column; gap: 22px; }
  .sk-row { display: grid; grid-template-columns: 200px 1fr; gap: 24px; }
  .sk-row .skeleton + .skeleton { margin-top: 0; }
</style>
