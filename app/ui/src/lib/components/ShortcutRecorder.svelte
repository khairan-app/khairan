<script module lang="ts">
  /** Stops the recorder that is listening, so that only one listens at a time. */
  let stopActive: (() => void) | null = null;
</script>

<script lang="ts">
  // Records a global shortcut from the keys pressed (#1082): one or two modifiers and a key, or
  // the same modifier twice. The rules and the recording live in `shortcuts.ts`; this component
  // only listens to the keyboard while it is recording. It never runs a global action.
  import { onDestroy, tick } from 'svelte';
  import { api } from '../api';
  import { t } from '../i18n.svelte';
  import { isMac, isWindows } from '../platform';
  import { formatShortcut } from '../listening';
  import { checkShortcut, onSidecar, ShortcutRecording, type RecordingResult } from '../shortcuts';
  import type { Permissions } from '../types';

  let {
    label,
    value,
    onchange,
    validate = () => null,
    types = false,
  }: {
    label: string;
    value: string;
    onchange: (text: string) => void;
    /** A message that refuses a recorded text (a shortcut already used), or null. */
    validate?: (text: string) => string | null;
    /** What the shortcut does types in other apps: macOS asks for Accessibility, whatever the keys. */
    types?: boolean;
  } = $props();

  let listening = $state(false);
  let error = $state('');
  let perms = $state<Permissions | null>(null);
  let rec: ShortcutRecording | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let button = $state<HTMLButtonElement>();

  const double = $derived(onSidecar(value));
  const asks = $derived(isMac && (double || (types && !!value.trim())));
  const needsAccessibility = $derived(asks && !!perms && perms.accessibility !== 'granted');
  // On Windows a lone Alt tap opens the focused app's menu bar, and a lone Win tap opens Start.
  const windowsNote = $derived.by(() => {
    const c = checkShortcut(value);
    return isWindows && 'canonical' in c && (c.canonical === 'Alt+Alt' || c.canonical === 'Cmd+Cmd');
  });
  // The Linux and Windows sidecars cannot see Fn (the keyboard handles it): they skip it.
  const fnNote = $derived.by(() => {
    const c = checkShortcut(value);
    return !isMac && 'canonical' in c && c.canonical === 'Fn+Fn';
  });

  // The permission is read again when the window gets the focus back (after granting it).
  $effect(() => {
    if (!asks) return;
    const read = () => api.getPermissions().then((p) => (perms = p)).catch(() => {});
    read();
    window.addEventListener('focus', read);
    return () => window.removeEventListener('focus', read);
  });

  function finish(r: RecordingResult | null) {
    if (!r) return;
    if ('cancelled' in r) return stop();
    if ('error' in r) {
      error = r.error;
      return;
    }
    const refused = validate(r.text);
    if (refused) {
      error = refused;
      return;
    }
    stop();
    onchange(r.text);
  }

  function schedule() {
    clearTimeout(timer);
    const since = rec?.pendingSince;
    if (since == null) return;
    timer = setTimeout(() => finish(rec?.expire(performance.now() + 1) ?? null), 401);
  }

  function onKeydown(e: KeyboardEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat) return;
    error = '';
    clearTimeout(timer);
    finish(rec?.keydown({ key: e.key, code: e.code, timeStamp: e.timeStamp }) ?? null);
    if (listening) schedule();
  }

  function onKeyup(e: KeyboardEvent) {
    e.preventDefault();
    e.stopPropagation();
    finish(rec?.keyup({ key: e.key, code: e.code, timeStamp: e.timeStamp }) ?? null);
    if (listening) schedule();
  }

  /** The window lost the keyboard (the Start menu, ⌘Tab): it is not told of the keys released since, so none counts as held. */
  function onBlur() {
    clearTimeout(timer);
    rec = new ShortcutRecording(isMac);
  }

  function start() {
    stopActive?.();
    stopActive = () => stop(false);
    rec = new ShortcutRecording(isMac);
    error = '';
    listening = true;
    window.addEventListener('keydown', onKeydown, true);
    window.addEventListener('keyup', onKeyup, true);
    window.addEventListener('blur', onBlur);
  }

  function unlisten() {
    if (listening) stopActive = null;
    clearTimeout(timer);
    window.removeEventListener('keydown', onKeydown, true);
    window.removeEventListener('keyup', onKeyup, true);
    window.removeEventListener('blur', onBlur);
  }

  function stop(refocus = true) {
    unlisten();
    listening = false;
    rec = null;
    if (refocus) tick().then(() => button?.focus());
  }

  onDestroy(unlisten);

  // In the notation of the system, as everywhere else (« En direct », the tray): « ⌃⌥S » and
  // « ⌥ ⌥ » on a Mac, « Ctrl+Alt+S » and « Alt Alt » on Linux and Windows.
  const shown = $derived(formatShortcut(value));
</script>

<div class="rec">
  <div class="line">
    <span class="val mono" class:off={!value.trim() && !listening} aria-live="polite">
      {#if listening}{t('Appuyez sur les touches…')}{:else if value.trim()}{shown}{:else}{t('Désactivé')}{/if}
    </span>
    {#if listening}
      <button type="button" class="btn ghost sm" onclick={() => stop()}>{t('Annuler')}</button>
    {:else}
      <button bind:this={button} type="button" class="btn sm" aria-label={`${t('Modifier')} : ${label}`} onclick={start}>{t('Modifier')}</button>
      {#if value.trim()}<button type="button" class="btn ghost sm" aria-label={`${t('Effacer')} : ${label}`} onclick={() => onchange('')}>{t('Effacer')}</button>{/if}
    {/if}
  </div>
  {#if error}<p class="err small" role="alert">{t(error)}</p>{/if}
  {#if needsAccessibility}
    <p class="hint small">
      {t('Autorisation Accessibilité nécessaire')}
      <button type="button" class="btn ghost sm" onclick={() => api.openPermissionSettings('accessibility')}>{t('Ouvrir les Réglages Système')}</button>
    </p>
  {/if}
  {#if windowsNote}<p class="hint small">{t('Sous Windows, un appui seul sur Alt ou sur Windows ouvre le menu de l’app ou le menu Démarrer.')}</p>{/if}
  {#if fnNote}<p class="hint small">{t('Fn deux fois ne marche que sur Mac.')}</p>{/if}
</div>

<style>
  .rec { display: flex; flex-direction: column; gap: 4px; align-items: flex-end; }
  .line { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 6px; }
  .val { min-width: 120px; padding: 4px 8px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text); font-size: 12.5px; text-align: center; }
  .val.off { color: var(--text-2); }
  .err { margin: 0; color: var(--err); }
  .hint { margin: 0; color: var(--text-2); }
</style>
