<script lang="ts">
  // Quick capture window (#1179, 440×320), over the app the user is in. Mounted by `capture-main.ts`
  // without the rest of the interface: it must open fast. Its state is `capture.svelte.ts`; what
  // it may call is `window_commands.rs` (`CAPTURE`).
  import { onMount, tick } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import {
    capture,
    captureClosed,
    captureReason,
    captureShown,
    captureTooLong,
    captureTyped,
    chooseConfidential,
    chooseMode,
    chooseProject,
    eraseCapture,
    flushCapture,
    forgetCapture,
    meetingChanged,
    restoreCapture,
    saveCapture,
    type CaptureMeeting,
  } from '../lib/capture.svelte';
  import { composing } from '../lib/composition';
  import { setLang, t } from '../lib/i18n.svelte';
  import { normalizeLiveState } from '../lib/listening';
  import { modKey } from '../lib/platform';
  import { roving } from '../lib/roving';
  import { applyTheme } from '../lib/themes';
  import type { LiveState, ProjectSummary, Settings } from '../lib/types';
  import Icon from '../lib/components/Icon.svelte';

  let field: HTMLTextAreaElement | undefined = $state();
  let picker: HTMLButtonElement | undefined = $state();
  /** `null` until the picker is first opened. */
  let projects = $state<ProjectSummary[] | null>(null);
  let open = $state(false);
  let meeting = $state.raw<CaptureMeeting | null>(null);

  const chosen = $derived(projects?.find((p) => p.id === capture.projectId));
  // The list is read when the picker opens: until then the chosen project has no name here.
  const projectLabel = $derived(
    capture.projectId === null
      ? t('Sans projet')
      : (chosen?.name ?? (capture.projectId === meeting?.project_id ? t('Projet de la réunion') : t('Projet choisi'))),
  );
  const confidential = $derived(capture.confidential || !!chosen?.confidential);
  const reason = $derived(captureReason());
  const keys = $derived(modKey === '⌘' ? '⌘↩' : `${modKey}${t('Entrée')}`);

  function meetingOf(raw: LiveState): CaptureMeeting | null {
    const s = normalizeLiveState(raw);
    return s.meeting && (s.state === 'listening' || s.state === 'paused') ? s.meeting : null;
  }
  async function readLive() {
    try {
      meeting = meetingOf(await api.liveState());
    } catch {
      // Unknown: the events tell.
    }
  }
  function settings(s: Settings) {
    setLang(s.profile?.language ?? 'auto');
    applyTheme(s.profile?.color_theme);
  }

  async function focusField() {
    await tick();
    field?.focus();
    field?.setSelectionRange(field.value.length, field.value.length);
  }

  onMount(() => {
    // The same background as the menu bar panel (`app.css`).
    document.documentElement.classList.add('tray');
    api.getSettings().then(settings).catch(() => {});
    const offs = [
      onEvent('steno://settings', settings),
      onEvent('steno://live', (s) => {
        meeting = meetingOf(s);
        meetingChanged(meeting);
      }),
      onEvent('steno://data-deleted', () => {
        forgetCapture();
        // The names read for the picker are deleted projects'.
        projects = null;
        open = false;
      }),
      // Sent by the app each time the window is closed (whatever closed it) or shown again.
      onEvent('steno://navigate', ({ route }) => {
        if (route === '/capture/closed') {
          captureClosed();
          open = false;
          // Keys typed at the next showing go to the text, not to the last button used.
          field?.focus();
          return;
        }
        if (route !== '/capture') return;
        open = false;
        captureShown(meeting);
        void focusField();
        void readLive().then(() => meetingChanged(meeting));
      }),
    ];
    window.addEventListener('blur', flushCapture);
    // Shown only once the meeting is known and the field has the focus: nothing typed is lost,
    // and nothing is saved as ordinary during a confidential meeting.
    void readLive().then(async () => {
      captureShown(meeting);
      await focusField();
      api.captureWindow('ready').catch(() => {});
    });
    return () => {
      offs.forEach((off) => off());
      window.removeEventListener('blur', flushCapture);
    };
  });

  function close() {
    open = false;
    flushCapture();
    api.captureWindow('close').catch(() => {});
  }

  async function save() {
    if (await saveCapture()) close();
  }

  async function togglePicker() {
    if (open) return closePicker();
    try {
      projects = (await api.listProjects(false)).sort((a, b) => a.name.localeCompare(b.name));
    } catch (e) {
      capture.error = e instanceof Error ? e.message : String(e);
      return;
    }
    open = true;
    await tick();
    document.querySelector<HTMLElement>('.plist [aria-checked="true"]')?.focus();
  }
  function closePicker() {
    open = false;
    picker?.focus();
  }
  function pick(id: number | null) {
    chooseProject(id);
    closePicker();
  }

  /** In the project list the arrows already choose: Enter or Space only closes it. */
  function listKeydown(e: KeyboardEvent) {
    if ((e.key !== 'Enter' && e.key !== ' ') || e.metaKey || e.ctrlKey) return;
    e.preventDefault();
    closePicker();
  }

  function onkeydown(e: KeyboardEvent) {
    if (composing(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      if (open) closePicker();
      else if (!capture.saving) close();
    } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void save();
    }
  }
</script>

<svelte:window
  {onkeydown}
  onpointerdown={(e) => {
    if (open && !(e.target as Element).closest('.proj')) open = false;
  }}
/>

<main class="capwin">
  <h1 class="sr-only">{t('Capture rapide')}</h1>
  <div class="seg-ctl" role="radiogroup" aria-label={t('Où écrire')} use:roving>
    <button type="button" role="radio" aria-checked={capture.mode === 'day'} onclick={() => chooseMode('day')}>{t('Note du jour')}</button>
    <button type="button" role="radio" aria-checked={capture.mode === 'new'} onclick={() => chooseMode('new')}>{t('Nouvelle note')}</button>
  </div>

  <textarea
    bind:this={field}
    class="input text"
    aria-label={capture.mode === 'day' ? t('Ajouter à la note du jour…') : t('Écrire une nouvelle note…')}
    placeholder={capture.mode === 'day' ? t('Ajouter à la note du jour…') : t('Écrire une nouvelle note…')}
    bind:value={capture.text}
    oninput={captureTyped}
    readonly={capture.saving}
  ></textarea>

  {#if reason}
    <p class="note small" role="status">
      <Icon name="lock" size={12} />
      {reason === 'meeting' ? t('Réunion confidentielle en cours : la note est confidentielle.') : t('Ce texte a été écrit pour une note confidentielle.')}
    </p>
  {/if}

  {#if capture.mode === 'new'}
    <div class="opts">
      <div class="proj">
        <button bind:this={picker} type="button" class="btn sm" aria-haspopup="true" aria-expanded={open} onclick={togglePicker}>
          <Icon name="project" size={13} /><span class="sr-only">{t('Projet')}{t(' : ')}</span><span class="ellipsis">{projectLabel}</span>
        </button>
        {#if open && projects}
          <!-- svelte-ignore a11y_interactive_supports_focus (the focus is on its radios) -->
          <div class="plist scroll" role="radiogroup" aria-label={t('Projet')} use:roving onkeydown={listKeydown}>
            <!-- A click picks; the arrow keys, which click too, only move and pick. -->
            <button type="button" role="radio" aria-checked={capture.projectId === null} onclick={(e) => (e.detail ? pick(null) : chooseProject(null))}>{t('Sans projet')}</button>
            {#each projects as p (p.id)}
              <button type="button" role="radio" aria-checked={capture.projectId === p.id} onclick={(e) => (e.detail ? pick(p.id) : chooseProject(p.id))}>{p.name}</button>
            {/each}
          </div>
        {/if}
      </div>
      <label class="check small">
        <input class="switch" type="checkbox" role="switch" checked={confidential} disabled={!!chosen?.confidential} onchange={(e) => chooseConfidential(e.currentTarget.checked)} />
        {t('Confidentielle')}
      </label>
    </div>
  {/if}

  {#if capture.error}<p class="note err small" role="alert">{capture.error}</p>{/if}
  {#if captureTooLong()}<p class="note small" role="status">{t('Texte trop long pour être gardé en entier : enregistrez-le.')}</p>{/if}

  <footer class="row">
    {#if capture.erased}
      <span class="faint small" role="status">{t('Brouillon effacé.')}</span>
      <button type="button" class="btn ghost sm" onclick={() => { restoreCapture(); void focusField(); }}>{t('Rétablir')}</button>
    {:else if capture.restored && capture.text}
      <button type="button" class="btn ghost sm" onclick={() => { eraseCapture(); void focusField(); }}>{t('Effacer')}</button>
    {/if}
    <span class="grow"></span>
    <kbd>{keys}</kbd>
    <button type="button" class="btn primary sm" onclick={save} disabled={capture.saving || !capture.text.trim()}>{t('Enregistrer')}</button>
  </footer>
</main>

<style>
  /* The menu bar panel's look (`Tray.svelte`): in Tauri on macOS the window gives the material and
     the rounded corners, elsewhere the page draws them. */
  .capwin {
    display: flex;
    flex-direction: column;
    gap: 8px;
    height: calc(100vh - 16px);
    margin: 8px;
    padding: 10px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--bg) 80%, transparent);
    box-shadow: 0 0 0 0.5px rgba(0, 0, 0, 0.22), 0 2px 6px rgba(20, 22, 40, 0.1);
    box-sizing: border-box;
  }
  :global(html.native-vibrancy) .capwin { height: 100vh; margin: 0; background: transparent; box-shadow: none; }
  :global(html.transparent-panel) .capwin { background: var(--bg); }
  .seg-ctl { align-self: flex-start; flex: none; }
  .text { flex: 1; min-height: 0; resize: none; width: 100%; box-sizing: border-box; }
  .note { display: flex; gap: 6px; align-items: center; margin: 0; color: var(--text-2); line-height: 1.35; }
  .note.err { color: var(--err); }
  .opts { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex: none; }
  .proj { position: relative; min-width: 0; }
  .proj > .btn { max-width: 230px; gap: 6px; }
  .plist {
    position: absolute;
    left: 0;
    bottom: calc(100% + 4px);
    width: 250px;
    max-height: 170px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    padding: 4px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-md);
    z-index: 1;
  }
  .plist button { all: unset; flex: none; padding: 5px 8px; min-height: 16px; border-radius: 6px; cursor: default; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .plist button:hover { background: var(--hover); }
  .plist button[aria-checked='true'] { background: var(--accent-soft); color: var(--accent-text); }
  .plist button:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  footer { flex: none; gap: 8px; min-height: 28px; }
</style>
