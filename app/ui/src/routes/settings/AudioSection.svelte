<script lang="ts">
  import SettingsRow from '../../lib/components/SettingsRow.svelte';
  import { cannotRetranscribe, languageName, transcriptionLanguages, unlistedLanguage } from '../../lib/languages';
  import type { Settings } from '../../lib/types';
  import TagInput from '../../lib/components/TagInput.svelte';
  import CallApps from './CallApps.svelte';
  import InputDevice from './InputDevice.svelte';
  import Advanced from './Advanced.svelte';
  import AddCallApp from './AddCallApp.svelte';
  import { t, tk } from '../../lib/i18n.svelte';
  import { isLinux, isMac, isWindows } from '../../lib/platform';
  import ShortcutRecorder from '../../lib/components/ShortcutRecorder.svelte';
  import { SHORTCUT_IDS, shortcutTakenBy, type ShortcutId } from '../../lib/shortcuts';
  import FieldError from './FieldError.svelte';
  import DesktopShortcuts from '../../lib/components/DesktopShortcuts.svelte';

  let { settings = $bindable() }: { settings: Settings } = $props();
  const SHORTCUTS = SHORTCUT_IDS;
  /** Refuses a recorded value that another shortcut already holds (the core checks it again on saving). */
  function taken(id: ShortcutId, text: string): string | null {
    const other = shortcutTakenBy(text, id, settings.audio.shortcuts);
    const label = SHORTCUTS.find((s) => s.id === other)?.label;
    return label ? t('Ce raccourci est déjà utilisé par « {label} »', { label: t(label) }) : null;
  }
  const FINAL_LANGUAGES = [['auto', tk('Automatique (langue de l’interface)')], ['off', tk('Désactivée (garder le direct)')], ...transcriptionLanguages(isLinux || isWindows)] as const;
</script>

<InputDevice bind:settings={settings} />

<CallApps bind:settings={settings} />

<h2 class="group-title">{t('Transcription vocale')}</h2>
<SettingsRow label={t('Retranscription finale')} hint={t('À la fin de la réunion, un modèle plus précis réécrit la transcription dans la langue choisie (évite le mélange français / anglais). Premier usage : téléchargement d’environ 1 Go.')} for="final-tr">
    <select id="final-tr" aria-describedby="final-tr-desc" class="input" value={settings.audio.final_transcription ?? 'auto'} onchange={(e) => (settings.audio.final_transcription = e.currentTarget.value)}>
      {#each FINAL_LANGUAGES as [v, l] (v)}<option value={v}>{t(l)}</option>{/each}
      {#if unlistedLanguage(settings.audio.final_transcription, FINAL_LANGUAGES)}<option value={settings.audio.final_transcription}>{languageName(settings.audio.final_transcription!)}</option>{/if}
    </select>
    {#if cannotRetranscribe(settings.audio.final_transcription, isLinux || isWindows)}<p class="faint small">{isWindows ? t('Sous Windows, la retranscription de fin de réunion ne se fait qu’en français, anglais, espagnol ou allemand : dans cette langue, la réunion garde la transcription du direct.') : t('Sous Linux, la retranscription de fin de réunion ne se fait qu’en français, anglais, espagnol ou allemand : dans cette langue, la réunion garde la transcription du direct.')}</p>{/if}
</SettingsRow>
<SettingsRow label={t('Vocabulaire')} hint={t('Noms de services, d’équipe, produits : aide la transcription.')}>
  <TagInput bind:values={settings.audio.vocabulary} label={t('Vocabulaire')} placeholder="ms-booking, CYGNE…" />
</SettingsRow>
{#if isMac}
  <SettingsRow label={t('Île pendant l’écoute')} hint={t('En haut au centre de l’écran, fondue dans l’encoche de la caméra (sinon juste sous la barre de menus) : l’écoute en cours et sa durée. Au survol : les dernières phrases, Arrêter et Demander à Khairan. Masquée quand la fenêtre de Khairan est au premier plan ; aucun texte en aparté ni en réunion confidentielle.')}>
      <label class="check toggle"><span>{t('Afficher l’île')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.audio.island} /></label>
  </SettingsRow>
{/if}
<SettingsRow label={t('Raccourcis globaux')} hint={isLinux ? t('Cliquez sur Modifier, puis appuyez sur un ou deux modificateurs et une touche (Ctrl+Alt+S), ou deux fois sur le même modificateur (Alt Alt). La fin d’un appel n’arrête pas l’écoute : bouton, raccourci, icône de la barre d’état ou voix.') : isWindows ? t('Cliquez sur Modifier, puis appuyez sur un ou deux modificateurs et une touche (Ctrl+Alt+S), ou deux fois sur le même modificateur (Alt Alt). La fin d’un appel n’arrête pas l’écoute : bouton, raccourci, icône de la zone de notification ou voix.') : t('Cliquez sur Modifier, puis appuyez sur un ou deux modificateurs et une touche (⌃⌥S), ou deux fois sur le même modificateur (⌥ ⌥). La fin d’un appel n’arrête pas l’écoute : bouton, raccourci, barre d’état ou voix.')}>
    {#each SHORTCUTS as sc (sc.id)}
      <div class="sc" data-setting="shortcut-{sc.id}"><span>{t(sc.label)}</span><ShortcutRecorder label={t(sc.label)} value={settings.audio.shortcuts[sc.id]} validate={(text) => taken(sc.id, text)} onchange={(text) => (settings.audio.shortcuts[sc.id] = text)} /></div>
      <FieldError path="audio.shortcuts.{sc.id}" />
    {/each}
    <DesktopShortcuts shortcuts={settings.audio.shortcuts} />
</SettingsRow>

<Advanced paths={['audio.silence_ms', 'audio.call_apps']}>
<SettingsRow label={t('Fin de phrase')} hint={t('Silence qui termine une phrase.')} for="silence">
    <div class="row">
      <input id="silence" aria-describedby="silence-desc" type="range" min="400" max="2500" step="100" bind:value={settings.audio.silence_ms} />
      <span class="val small tnum">{settings.audio.silence_ms} ms</span>
    </div>
</SettingsRow>
  <AddCallApp bind:settings={settings} />
</Advanced>

<style>
  .group-title { margin: 28px 0 -12px 4px; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); letter-spacing: 0.01em; }
  input[type='range'] { width: 280px; accent-color: var(--accent); }
  .val { min-width: 64px; height: 24px; display: inline-grid; place-items: center; padding: 0 8px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text-2); font-weight: 500; }
  .sc { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: start; gap: 4px 12px; color: var(--text-2); }
</style>
