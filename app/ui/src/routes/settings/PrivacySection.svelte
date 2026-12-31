<script lang="ts">
  import { flushSync, onMount } from 'svelte';
  import SettingsRow from '../../lib/components/SettingsRow.svelte';
  import { api } from '../../lib/api';
  import type { MemoFilesUsage, RememberedVoice, Settings } from '../../lib/types';
  import { formatBytes, shortDate } from '../../lib/format';
  import { confirmDialog, copyText, toast, toastError, undoButton } from '../../lib/ui.svelte';
  import { navigate } from '../../lib/router.svelte';
  import { clearOpened } from '../../lib/opened.svelte';
  import { clearHomeDraft } from '../../lib/homeDraft.svelte';
  import { clearHiddenSummaries } from '../../lib/summaryMissing';
  import { forgetCaptureDraft } from '../../lib/draft';
  import Icon from '../../lib/components/Icon.svelte';
  import TagInput from '../../lib/components/TagInput.svelte';
  import NumberInput from '../../lib/components/NumberInput.svelte';
  import { defaultConsentMessage } from '../../lib/listening';
  import { participantNotice } from '../../lib/participantNotice';
  import { t, tn } from '../../lib/i18n.svelte';
  import { isWindows } from '../../lib/platform';
  import { changeSettings, useAutosave } from './autosave.svelte';

  let { settings = $bindable() }: { settings: Settings } = $props();
  let filesUsage = $state<MemoFilesUsage | null>(null);

  onMount(() => {
    void api.memoFilesUsage().then(
      (u) => (filesUsage = u),
      () => {},
    );
    void loadVoices();
  });

  const autosave = useAutosave();

  // The people remembered (#1029): listed even with the switch off, as long as there is somebody.
  let voices = $state<RememberedVoice[]>([]);
  async function loadVoices() {
    try {
      voices = (await api.listRememberedVoices()) ?? [];
    } catch (e) {
      toastError(e);
    }
  }

  /** Turned off, what waits for a name goes at once (the core); the people remembered are asked about. */
  async function setRememberVoices(on: boolean) {
    settings.privacy.remember_voices = on;
    if (on) return;
    try {
      await autosave?.commit();
      await loadVoices();
      if (!voices.length) return;
      if (!(await confirmDialog({
        title: t('Effacer aussi les voix mémorisées ?'),
        message: t('Gardées, elles ne sont plus comparées à rien tant que le réglage est désactivé.'),
        cancel: t('Les garder'),
        confirm: t('Les effacer'),
        danger: true,
      }))) return;
      await api.forgetAllVoices();
      await loadVoices();
    } catch (e) {
      toastError(e);
    }
  }

  async function forgetVoice(person: RememberedVoice) {
    if (!(await confirmDialog({
      title: t('Oublier la voix de {name} ?', { name: person.name }),
      message: t('Son nom ne sera plus proposé dans les prochaines réunions.'),
      confirm: t('Oublier'),
      danger: true,
    }))) return;
    try {
      await api.forgetVoice(person.id);
      await loadVoices();
    } catch (e) {
      toastError(e);
    }
  }
  // Read from the settings, so that a refused confirmation also brings the switch back.
  const keepForever = $derived(settings.privacy.transcript_retention_days === null);
  /** The number of days shown again when "Conserver indéfiniment" is turned off. */
  let lastRetention = 90;
  function setKeepForever(on: boolean) {
    if (on) {
      lastRetention = settings.privacy.transcript_retention_days ?? lastRetention;
      settings.privacy.transcript_retention_days = null;
    } else {
      settings.privacy.transcript_retention_days = lastRetention;
      // The number can still be changed: asked about once its field is left, not before.
      flushSync();
      const field = document.getElementById('transcript-ret');
      field?.focus();
      if (field) autosave?.hold(field, 'privacy.transcript_retention_days');
    }
  }

  const undoToast = (text: string, change: Parameters<typeof changeSettings>[0]) =>
    toast(text, 'info', { action: undoButton(() => void changeSettings(change).catch(toastError)) });

  function defaultMessage() {
    const custom = settings.privacy.consent_message;
    const standard = defaultConsentMessage();
    settings.privacy.consent_message = standard;
    if (custom.trim() && custom !== standard)
      undoToast(t('Message par défaut rétabli.'), (s) => (s.privacy.consent_message = custom));
  }

  /** A title no longer excluded lets the next meetings reach the agent, with nothing to show it. */
  function setExcluded(next: string[]) {
    const before = [...settings.privacy.excluded_titles];
    settings.privacy.excluded_titles = next;
    for (const [i, word] of before.entries()) {
      if (next.includes(word)) continue;
      undoToast(t('« {word} » retiré des titres exclus.', { word }), (s) => {
        if (!s.privacy.excluded_titles.includes(word)) s.privacy.excluded_titles = [...s.privacy.excluded_titles.slice(0, i), word, ...s.privacy.excluded_titles.slice(i)];
      });
    }
  }

  /** Copies the detailed notice for a meeting invitation, with the retention settings shown above. */
  async function copyNotice(lang: 'fr' | 'en') {
    if (await copyText(participantNotice(lang, settings.privacy))) toast(t('Avis copié : collez-le dans l’invitation à la réunion.'));
  }

  async function pickExport() {
    try {
      const p = await api.pickFolder();
      if (p) settings.privacy.auto_export_dir = p;
    } catch (e) {
      toastError(e);
    }
  }

  async function wipe() {
    const linked = await api.deviceSyncStatus().then((s) => s.devices.length > 0).catch(() => false);
    // Windows: the calendars added in Settings go too (their addresses are secrets); elsewhere there are none to lose.
    const message = isWindows
      ? t('Toutes les réunions, transcriptions, comptes rendus, demandes, notes et projets, les dépôts et connecteurs enregistrés, les calendriers ajoutés et leurs adresses privées, ainsi que les sauvegardes et les journaux de Khairan, seront effacés de cet ordinateur. Les autres réglages sont conservés, comme l’historique que votre agent IA garde de son côté. Cette action est irréversible.')
      : t('Toutes les réunions, transcriptions, comptes rendus, demandes, notes et projets, les dépôts et connecteurs enregistrés, ainsi que les sauvegardes et les journaux de Khairan, seront effacés de cet ordinateur. Les réglages sont conservés, comme l’historique que votre agent IA garde de son côté. Cette action est irréversible.');
    if (!(await confirmDialog({
      title: t('Tout supprimer ?'),
      message: linked ? `${message} ${t('Vos autres appareils gardent leurs données : cet ordinateur cesse d’abord de se synchroniser avec eux.')}` : message,
      confirm: t('Continuer'),
      danger: true,
    }))) return;
    if (!(await confirmDialog({
      title: t('Confirmation finale'),
      message: t('Dernière vérification avant l’effacement définitif.'),
      confirm: t('Tout supprimer'),
      danger: true,
      typeToConfirm: t('SUPPRIMER'),
    }))) return;
    try {
      await api.deleteAllData();
      filesUsage = { files: 0, bytes: 0 };
      voices = [];
      // The meetings remembered for the palette: their ids hold their dates and titles.
      clearOpened();
      // The home's draft, kept locally: user text too.
      clearHomeDraft();
      // The meetings hidden from the home screen, by their ids too.
      clearHiddenSummaries();
      forgetCaptureDraft();
      toast(t('Toutes les données ont été supprimées.'));
      navigate('/meetings');
    } catch (e) {
      toastError(e);
    }
  }
</script>

<SettingsRow label={t('Réécoute des réunions')} hint={t('Pour réécouter une phrase depuis la transcription. Une seule piste compacte, sans les apartés, qui reste sur cet ordinateur : jamais exportée, partagée ni envoyée à une IA, et jamais pour une réunion confidentielle.')}>
    <label class="check toggle"><span>{t('Conserver l’audio des nouvelles réunions')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.privacy.keep_meeting_audio} /></label>
    <p class="small faint">{t('Modifiable pour chaque réunion. Informez les participants que la réunion est enregistrée et obtenez leur accord. Supprimé avec la réunion quand elle quitte la corbeille, et par la durée de conservation des transcriptions.')}</p>
</SettingsRow>
<SettingsRow label={t('Fichiers audio temporaires')} hint={t('Fichiers de travail de chaque réunion, lus pour identifier les intervenants et pour la retranscription de fin de réunion. Supprimés une fois le traitement terminé, après le délai réglé. Ils ne se réécoutent pas : pour réécouter une réunion, voir « Conserver l’audio des nouvelles réunions ».')} for="audio-ret">
    <label class="row small">{t('Supprimer après')} <NumberInput id="audio-ret" aria-describedby="audio-ret-desc" class="input num" min={0} max={30} bind:value={settings.privacy.audio_retention_days} /> {t('jours')} <span class="faint">{t('(0 = dès la fin du traitement)')}</span></label>
</SettingsRow>
<SettingsRow label={t('Transcriptions')} hint={t('Les comptes rendus sont conservés.')}>
    <label class="check toggle"><span>{t('Conserver indéfiniment')}</span><input class="switch" type="checkbox" role="switch" checked={keepForever} onchange={(e) => setKeepForever(e.currentTarget.checked)} /></label>
    {#if !keepForever}
      <label class="row small">{t('Supprimer après')} <NumberInput id="transcript-ret" class="input num" min={1} bind:value={settings.privacy.transcript_retention_days} /> {t('jours')}</label>
    {/if}
</SettingsRow>
<SettingsRow label={t('Export automatique')} hint={t('Un fichier markdown par réunion terminée.')}>
    <div class="row">
      <span class="path mono small grow ellipsis">{settings.privacy.auto_export_dir ?? t('Désactivé')}</span>
      <button class="btn sm" onclick={pickExport}><Icon name="folder" size={13} />{t('Choisir…')}</button>
      {#if settings.privacy.auto_export_dir}<button class="btn sm ghost" onclick={() => (settings.privacy.auto_export_dir = null)}>{t('Désactiver')}</button>{/if}
    </div>
    {#if settings.privacy.auto_export_dir}
      <label class="check toggle"><span>{t('Format coffre de notes (Obsidian…)')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.privacy.auto_export_vault} /></label>
      <p class="small faint">{t('Noms de fichiers lisibles avec la date et le titre, en-tête YAML (date, projet, participants, durée), actions en cases à cocher. Les fichiers déjà écrits sont réécrits dans le nouveau format.')}</p>
      {#if settings.privacy.auto_export_vault}
        <label class="check toggle"><span>{t('Liens [[…]] vers le projet et les participants')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.privacy.auto_export_wikilinks} /></label>
      {/if}
    {/if}
</SettingsRow>
<SettingsRow label={t('Prévenir les participants')} hint={t('Le RGPD impose d’informer les personnes transcrites. Le message se copie depuis la vue En direct, pour le coller dans le chat de l’appel.')} for="consent-msg">
    <label class="check toggle"><span>{t('Le rappeler au début de chaque écoute')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.privacy.consent_reminder} /></label>
    <textarea id="consent-msg" aria-describedby="consent-msg-desc" class="input" rows="4" maxlength="2000" bind:value={settings.privacy.consent_message}></textarea>
    <button class="btn sm ghost" type="button" onclick={defaultMessage}>{t('Revenir au message par défaut')}</button>
    <p class="small faint">{t('Avis détaillé pour une invitation : ce que fait Khairan, la durée de conservation réglée ci-dessus et comment demander la suppression. Ce n’est pas un avis juridique.')}</p>
    <div class="row wrap">
      <button class="btn sm" type="button" onclick={() => copyNotice('fr')}><Icon name="copy" size={13} />{t('Copier l’avis en français')}</button>
      <button class="btn sm" type="button" onclick={() => copyNotice('en')}><Icon name="copy" size={13} />{t('Copier l’avis en anglais')}</button>
    </div>
</SettingsRow>
<SettingsRow label={t('Voix des personnes')} hint={t('Seulement les voix que vous choisissez, gardées sur cet ordinateur, pour proposer le nom la fois suivante. Les personnes concernées doivent être d’accord.')}>
    <label class="check toggle"><span>{t('Retenir la voix des personnes')}</span><input class="switch" type="checkbox" role="switch" checked={settings.privacy.remember_voices} onchange={(e) => setRememberVoices(e.currentTarget.checked)} /></label>
    <p class="small faint">{t('En nommant une personne dans la transcription, cochez la case pour retenir sa voix. Jamais pour une réunion confidentielle.')}</p>
    {#if voices.length}
      <ul class="voices" aria-label={t('Voix mémorisées')}>
        {#each voices as v (v.id)}
          <li class="row">
            <span class="grow">
              <span class="who">{v.name}</span>
              <span class="small faint">{t('Dernière réunion : {date}', { date: shortDate(v.last_meeting) })} · {tn(v.meetings, '{n} réunion', '{n} réunions')}</span>
            </span>
            <button class="btn sm ghost icon" type="button" aria-label={t('Oublier la voix de {name}', { name: v.name })} title={t('Oublier la voix de {name}', { name: v.name })} onclick={() => forgetVoice(v)}><Icon name="trash" size={14} /></button>
          </li>
        {/each}
      </ul>
    {/if}
</SettingsRow>
<SettingsRow label={t('Réunions exclues')} hint={t('Transcrites, mais marquées confidentielles si le titre contient l’un de ces mots.')}>
  <TagInput bind:values={() => settings.privacy.excluded_titles, setExcluded} label={t('Titres exclus')} placeholder={t('Ex. RH, médical…')} />
</SettingsRow>
<SettingsRow label={t('Réunions confidentielles')} hint={t('Aucun appel à une IA qui quitte l’ordinateur : ni agent IA, ni agent de secours, ni vérification avec le code et les outils, ni question, ni export automatique.')}>
    <label class="check toggle"><span>{t('Compte rendu local pour les réunions confidentielles')}</span><input class="switch" type="checkbox" role="switch" bind:checked={settings.privacy.confidential_local_summary} /></label>
    <p class="small faint">{t('Rédigé sur cet ordinateur par l’IA locale, jamais par l’agent IA choisi. Il faut un modèle téléchargé (Réglages → Agent IA → IA locale) ; sinon, pas de compte rendu.')}</p>
</SettingsRow>
<SettingsRow label={t('Pièces jointes des notes')} hint={t('Fichiers stockés sur cet ordinateur dans le dossier des données. Jamais inclus dans les sauvegardes automatiques.')}>
    <p class="small tnum" data-memo-files-usage>
      {#if filesUsage === null}
        {t('Calcul…')}
      {:else if filesUsage.files === 0}
        {t('Aucune pièce jointe (0 o)')}
      {:else}
        {t('{count} · {size}', { count: tn(filesUsage.files, '{n} fichier', '{n} fichiers'), size: formatBytes(filesUsage.bytes) })}
      {/if}
    </p>
</SettingsRow>
<SettingsRow label={t('Tout supprimer')} class="danger-zone">
    <p class="muted small">{isWindows ? t('Efface toutes les données de Khairan sur cet ordinateur, calendriers ajoutés compris. Les autres réglages sont conservés.') : t('Efface toutes les données de Khairan sur cet ordinateur. Les réglages sont conservés.')}</p>
    <div><button class="btn danger" onclick={wipe}><Icon name="trash" size={14} />{t('Tout supprimer…')}</button></div>
</SettingsRow>

<style>
  /* The number fields are rendered by NumberInput. */
  .row.small :global(.num) { width: 70px; height: 24px; }
  .row.small { gap: 6px; }
  .path { height: 28px; display: flex; align-items: center; padding: 0 10px; background: var(--surface-2); border-radius: 7px; color: var(--text-2); }
  .voices { list-style: none; margin: 0; padding: 0; }
  .voices li { gap: 10px; align-items: center; padding: 4px 0; border-top: 1px solid var(--line); }
  .voices .grow { display: flex; flex-direction: column; min-width: 0; }
  .voices .who { overflow-wrap: anywhere; }
  .voices button { min-width: 24px; min-height: 24px; }
  /* The row is rendered by SettingsRow. */
  :global(.field.danger-zone) { margin-top: 28px; border-color: color-mix(in srgb, var(--err) 30%, transparent) !important; }
  :global(.field.danger-zone > .field-label) { color: var(--err); }
</style>
