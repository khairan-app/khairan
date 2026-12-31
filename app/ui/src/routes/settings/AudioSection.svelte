<script lang="ts">
  import SettingsRow from '../../lib/components/SettingsRow.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { live } from '../../lib/live.svelte';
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
  import { offeredShortcuts, SHORTCUT_IDS, shortcutTakenBy, unusableHere, type ShortcutId } from '../../lib/shortcuts';
  import FieldError from './FieldError.svelte';
  import DesktopShortcuts from '../../lib/components/DesktopShortcuts.svelte';

  let { settings = $bindable() }: { settings: Settings } = $props();
  const SHORTCUTS = offeredShortcuts();
  /** Refuses a recorded value that another shortcut already holds (the core checks it again on saving). */
  function taken(id: ShortcutId, text: string): string | null {
    const other = shortcutTakenBy(text, id, settings.audio.shortcuts);
    const label = SHORTCUT_IDS.find((s) => s.id === other)?.label;
    return label ? t('Ce raccourci est déjà utilisé par « {label} »', { label: t(label) }) : null;
  }
  const FINAL_LANGUAGES = [['auto', tk('Automatique (langue de l’interface)')], ['off', tk('Désactivée (garder le direct)')], ...transcriptionLanguages(isLinux || isWindows)] as const;
</script>

<!-- Where the menu by the clock and the notification lead when nothing can be listened to. The region is always there: a screen
     reader misses one that comes with its text. -->
<div role="alert">
  {#if (live.s.sidecar === 'missing' || live.s.sidecar === 'error') && live.s.last_error}
    <p class="broken" data-audio-broken><Icon name="warn" size={16} />{live.s.last_error}</p>
  {/if}
</div>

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
      <div class="sc" data-setting="shortcut-{sc.id}"><span>{t(sc.label)}</span><ShortcutRecorder label={t(sc.label)} value={settings.audio.shortcuts[sc.id]} validate={(text) => unusableHere(sc.id, text) ?? taken(sc.id, text)} types={sc.id === 'dictate_here'} onchange={(text) => (settings.audio.shortcuts[sc.id] = text)} /></div>
      <FieldError path="audio.shortcuts.{sc.id}" />
      {#if sc.id === 'dictate_here'}
        <p class="faint small here">{isWindows ? t('Écrit votre dictée là où se trouve le curseur, dans l’app au premier plan. Par exemple : appuyez deux fois sur Ctrl et gardez la touche enfoncée.') : t('Écrit votre dictée là où se trouve le curseur, dans l’app au premier plan. Par exemple : appuyez deux fois sur ⌥ et gardez la touche enfoncée.')}</p>
        {#if settings.audio.shortcuts.dictate_here.trim()}
          <div class="here opts">
            <!-- Windows always types: its clipboard keeps a history and may go to the user's other computers. -->
            {#if isMac}
              <div role="radiogroup" aria-label={t('Insertion du texte')} class="choice" data-setting="dictation-insertion">
                <label class="check"><input type="radio" name="dictation-insertion" value="type" bind:group={settings.audio.dictation_insertion} /><span>{t('Taper le texte')}</span></label>
                <label class="check"><input type="radio" name="dictation-insertion" value="paste" bind:group={settings.audio.dictation_insertion} /><span>{t('Coller le texte')}</span></label>
              </div>
              <p class="faint small">{t('Collez quand une app refuse la frappe. Jamais pendant une réunion confidentielle : le texte y est toujours tapé.')}</p>
            {/if}
            <label class="check" data-setting="dictation-copy"><input type="checkbox" bind:checked={settings.audio.dictation_keep_copy} /><span>{t('Garder aussi une copie dans les notes')}</span></label>
            <FieldError path="audio.dictation_insertion" />
            <FieldError path="audio.dictation_keep_copy" />
          </div>
        {/if}
      {/if}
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
  .broken { display: flex; align-items: flex-start; gap: 10px; margin: 0 0 10px; padding: 12px 16px; border: 1px solid color-mix(in srgb, var(--err) 35%, transparent); border-radius: var(--radius-lg); background: var(--err-soft); font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; }
  .broken > :global(.icon) { flex: none; margin-top: 2px; color: var(--err-text); }
  input[type='range'] { width: 280px; accent-color: var(--accent); }
  .val { min-width: 64px; height: 24px; display: inline-grid; place-items: center; padding: 0 8px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text-2); font-weight: 500; }
  /* The permission notice wraps, so the recorder stays on the line of its label. */
  .sc :global(.rec .hint) { max-width: 300px; text-align: right; }
  .here { margin: 0; }
  .opts { display: flex; flex-direction: column; gap: 6px; padding-left: 12px; border-left: 2px solid var(--surface-2); color: var(--text-2); }
  .opts p { margin: 0; }
  .choice { display: flex; flex-wrap: wrap; gap: 6px 18px; }
  .sc { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: start; gap: 4px 12px; color: var(--text-2); }
</style>
