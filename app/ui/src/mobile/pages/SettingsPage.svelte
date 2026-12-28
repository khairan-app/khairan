<script lang="ts">
  // The settings of the phone.
  import { onMount } from 'svelte';
  import { version } from '../../../package.json';
  import { api, onEvent, openExternal } from '../../lib/api';
  import { i18n, t } from '../../lib/i18n.svelte';
  import { applyTheme, COLOR_THEMES, DEFAULT_THEME } from '../../lib/themes';
  import type { Settings } from '../../lib/types';
  import { selectDialog, toast, toastError } from '../../lib/ui.svelte';
  import ExportPart from '../components/ExportPart.svelte';
  import Ico from '../components/Ico.svelte';
  import NavBar from '../components/NavBar.svelte';
  import ReadyRows from '../components/ReadyRows.svelte';
  import LicencesPart from '../components/LicencesPart.svelte';
  import Row from '../components/Row.svelte';
  import TranscriptionPart from '../components/TranscriptionPart.svelte';
  import WatchPart from '../components/WatchPart.svelte';
  import { agreedAis, withdraw } from '../aiAgreement.svelte';
  import { agreedWords } from '../aiWords';
  import { lockOn, microphone, openAppSettings, remindersOn, setLock, setReminders, shareLog, type Allowed } from '../native';
  import { isBeside, push, type Entry, type SettingsPart } from '../nav.svelte';
  import { calendarRead, showCalendar } from '../phoneCalendar.svelte';
  import { privacyPolicy } from '../policy';
  import { speech } from '../speech.svelte';
  import { sync } from '../sync.svelte';
  import { settingsLine } from '../syncWords';
  import { isAndroid } from '../system.svelte';
  import { readWatch, watch } from '../watch.svelte';

  let { entry, part }: { entry: Entry; part?: SettingsPart } = $props();
  let settings = $state.raw<Settings | null>(null);
  const load = () => api.getSettings().then((s) => (settings = s), toastError);
  onMount(() => {
    void load();
    return onEvent('steno://settings', (s) => (settings = s));
  });
  /** Saved over the settings as they are now: another page may have written since. */
  async function save(change: (s: Settings) => void) {
    try {
      const next = await api.getSettings();
      change(next);
      settings = await api.saveSettings(next);
    } catch (e) {
      toastError(e);
      void load();
    }
  }

  const THEMES = $derived({ auto: t('Comme le téléphone'), light: t('Clair'), dark: t('Sombre') });
  const LANGUAGES = $derived({ auto: t('Comme le téléphone'), fr: 'Français', en: 'English' });
  const theme = $derived(settings?.profile.theme ?? 'auto');
  const language = $derived(settings?.profile.language ?? 'auto');
  const colours = $derived(settings?.profile.color_theme ?? DEFAULT_THEME);
  const list = (o: Record<string, string>) => Object.entries(o).map(([value, label]) => ({ value, label }));

  async function pickTheme() {
    const v = await selectDialog({ title: t('Apparence'), label: t('Apparence'), options: list(THEMES), value: theme });
    if (v) await save((s) => (s.profile.theme = v as 'auto' | 'light' | 'dark'));
  }
  async function pickLanguage() {
    const v = await selectDialog({ title: t('Langue'), label: t('Langue'), options: list(LANGUAGES), value: language });
    if (v) await save((s) => (s.profile.language = v as 'auto' | 'fr' | 'en'));
  }
  function pickColours(id: string) {
    applyTheme(id);
    void save((s) => (s.profile.color_theme = id));
  }
  const CALENDAR = $derived({ granted: t('Visible'), denied: t('Refusé'), unknown: t('Masqué') });
  const themeName = $derived(COLOR_THEMES.find((x) => x.id === colours)?.label ?? '');
  const MICROPHONE = $derived<Record<Allowed, string>>({ granted: t('Autorisé'), denied: t('Refusé'), unknown: t('À autoriser'), none: t('Aucun') });
  let heard = $state<Allowed>('unknown');
  const hear = async (ask = true) => void (heard = await microphone(ask).catch(() => heard));
  onMount(() => {
    const again = () => document.visibilityState === 'visible' && void hear(false);
    again();
    document.addEventListener('visibilitychange', again);
    return () => document.removeEventListener('visibilitychange', again);
  });
  let reminded = $state(false);
  onMount(() => void readWatch());
  onMount(() => void remindersOn().then((on) => (reminded = on), () => {}));
  async function remind() {
    const on = !reminded;
    try {
      reminded = await setReminders(on);
      if (on && !reminded) toast(t('Khairan ne peut pas envoyer de notification. Autorisez-les dans les réglages du téléphone.'), 'info', { duration: 10_000, action: { label: t('Ouvrir'), run: () => void openAppSettings().catch(toastError) } });
    } catch (e) {
      toastError(e);
    }
  }
  let locked = $state(false);
  onMount(() => void (isAndroid && lockOn().then((on) => (locked = on), () => {})));
  async function lock() {
    try {
      const state = await setLock(!locked);
      locked = state === 'on';
      if (state === 'no_code') toast(t('Ce téléphone n’a pas de code : ajoutez-en un dans ses réglages pour verrouiller Khairan.'), 'info');
    } catch (e) {
      toastError(e);
    }
  }
  let withdrawing = $state(false);
  async function withdrawForAi() {
    withdrawing = true;
    try {
      await withdraw();
      toast(t('Accord retiré. Khairan vous le redemandera.'));
    } catch (e) {
      toastError(e);
    } finally {
      withdrawing = false;
    }
  }
  const open = (p: SettingsPart) => push({ kind: 'settings', part: p });
</script>

<NavBar {entry} />
{#if part === 'colours'}
  <h1 class="t1 inner">{t('Couleurs')}</h1>
  <div class="cd first" role="radiogroup" aria-label={t('Couleurs')}>
    {#each COLOR_THEMES as c (c.id)}
      <button type="button" class="rw" role="radio" aria-checked={colours === c.id} onclick={() => pickColours(c.id)}>
        <span class="dot" style:background="linear-gradient(135deg, {c.preview.light.accent} 50%, {c.preview.dark.accent} 50%)"></span><span><b>{t(c.label)}</b></span>
        {#if colours === c.id}<span class="ok"><Ico name="check" size={20} stroke={2.2} /></span>{/if}
      </button>
    {/each}
  </div>
{:else if part === 'privacy'}
  <h1 class="t1 inner">{t('Confidentialité')}</h1>
  <h2 class="st">{t('Ce qui reste ici')}</h2>
  <div class="cd text">
    <p>{t('Vos notes, vos réunions et vos réglages sont dans ce téléphone. Il n’y a ni compte, ni serveur de Khairan, ni mesure d’audience.')}</p>
    <p>{t('Le son de vos réunions ne quitte jamais ce téléphone, qui en écrit lui-même le texte. Si vous enregistrez avec votre montre, il passe directement ici, puis s’efface de la montre.')}</p>
    <p>{t('L’agenda est lu par l’app pour afficher votre journée. Rien n’y est écrit.')}</p>
    <p>{t('Une note ou une réunion confidentielle ne quitte jamais ce téléphone, sauf si vous la partagez vous-même.')}</p>
  </div>
  <h2 class="st">{t('Ce qui part')}</h2>
  <div class="cd text">
    <p>{t('Ce que vous partagez ou copiez, vers l’app que vous choisissez.')}</p>
    <p>{t('Si vous reliez un ordinateur : vos notes, vos projets et vos réunions terminées. Ils vont directement d’un appareil à l’autre, par le Wi-Fi ou par Tailscale, chiffrés. Ni ce qui est confidentiel, ni le son ne part.')}</p>
    <p>{t('Si vous demandez un compte rendu ou posez une question : l’IA choisie sur l’ordinateur lit vos questions, le texte de la réunion, vos notes et, si besoin, vos autres réunions et ce que vous lui laissez lire sur l’ordinateur. Ce qui est lu est envoyé à l’entreprise qui propose cette IA, sauf si c’est une IA locale.')} {t('Khairan vous la nomme et demande votre accord avant la première fois, puis si elle change.')}</p>
  </div>
  {#if agreedAis().length}
    <div class="cd"><Row icon="ask" label={t('Retirer mon accord pour l’IA')} sub={t('Donné pour {ais}. Khairan vous le redemandera.', { ais: agreedWords(agreedAis()) })} disabled={withdrawing} onclick={() => void withdrawForAi()} /></div>
  {/if}
  <h2 class="st">{t('Ce qui est téléchargé')}</h2>
  <div class="cd text">
    <p>{isAndroid ? t('Pour écrire le texte de vos réunions : un modèle et le fichier qui distingue les voix, depuis GitHub.') : t('Pour écrire le texte de vos réunions : le modèle de votre langue, fourni par Apple, et le fichier qui distingue les voix, depuis GitHub.')} {t('Rien de vos notes ni de vos réunions n’est envoyé pour ce téléchargement.')}</p>
  </div>
  <div class="cd"><Row icon="globe" label={t('Politique de confidentialité')} sub={t('S’ouvre dans votre navigateur')} more onclick={() => void openExternal(privacyPolicy(i18n.lang)).catch(toastError)} /></div>
  <h2 class="st">{t('Verrouillage')}</h2>
  {#if isAndroid}
    <div class="cd"><Row icon="lock" label={t('Verrouiller Khairan')} sub={t('Demandé à l’ouverture. Le code du téléphone marche aussi.')} checked={locked} onclick={() => void lock()} /></div>
  {:else}
    <div class="cd text"><p>{t('Pour verrouiller Khairan, maintenez le doigt sur l’icône de Khairan, puis touchez « Exiger Face ID » (ou « Exiger Touch ID » ou « Exiger le code », selon l’iPhone).')}</p></div>
  {/if}
{:else if part === 'mic'}
  <h1 class="t1 inner">{t('Micro')}</h1>
  <div class="cd first"><Row icon="mic" label={isAndroid ? t('Micro de ce téléphone') : t('Micro de l’iPhone')} value={MICROPHONE[heard]} more onclick={() => void (heard === 'unknown' ? hear() : openAppSettings().catch(toastError))} /></div>
  <p class="pp said">{t('Khairan écoute par le micro de ce téléphone, posé près de vous. Un casque Bluetooth qui se connecte n’y change rien.')}</p>
{:else if part === 'transcription'}
  <TranscriptionPart {settings} {save} />
{:else if part === 'watch'}
  <WatchPart {reminded} {remind} />
{:else if part === 'export'}
  <ExportPart />
{:else if part === 'licences'}
  <LicencesPart />
{:else if part === 'about'}
  <h1 class="t1 inner">{t('À propos')}</h1>
  <div class="cd first text">
    <p><b>Khairan {version}</b></p>
    <p>{t('Un logiciel libre, distribué sous licence MIT. Son code est public.')}</p>
  </div>
  <div class="cd"><Row icon="file" label={t('Licences')} sub={t('Khairan et les projets libres qu’il contient')} more onclick={() => open('licences')} /></div>
  <h2 class="st">{t('En cas de problème')}</h2>
  <div class="cd"><Row icon="share" label={t('Envoyer le journal technique')} sub={t('Il ne contient ni vos notes ni vos réunions')} onclick={() => void shareLog().catch(toastError)} /></div>
{:else}
  <h1 class="t1 inner">{t('Réglages')}</h1>
  <div class="cd first">
    <Row icon="refresh" label={t('Synchronisation')} sub={settingsLine(sync.status, sync.looking)} more current={isBeside('sync')} onclick={() => push({ kind: 'sync' })} />
    <Row icon="share" label={t('Exporter mes notes')} sub={sync.status && !sync.status.devices.length ? t('Vos notes ne sont que sur ce téléphone') : t('Dans un fichier .zip')} more current={isBeside('settings', 'export')} onclick={() => open('export')} />
    <Row icon="download" label={t('Importer des notes')} sub={t('D’une autre app, depuis des fichiers')} more current={isBeside('import')} onclick={() => push({ kind: 'import' })} />
  </div>
  <h2 class="st">{t('Affichage')}</h2>
  <div class="cd">
    <Row icon="moon" label={t('Apparence')} value={THEMES[theme]} more onclick={() => void pickTheme()} />
    <Row icon="palette" label={t('Couleurs')} value={themeName && t(themeName)} more current={isBeside('settings', 'colours')} onclick={() => open('colours')} />
    <Row icon="globe" label={t('Langue')} value={language === 'auto' ? (i18n.lang === 'fr' ? 'Français' : 'English') : LANGUAGES[language]} more onclick={() => void pickLanguage()} />
  </div>
  <h2 class="st">{t('Réunions')}</h2>
  <div class="cd">
    <Row icon="calendar" label={t('Agenda de ce téléphone')} value={CALENDAR[calendarRead.state]} more onclick={() => void (calendarRead.state === 'granted' ? openAppSettings().catch(toastError) : showCalendar())} />
    <Row icon="mic" label={t('Micro')} value={isAndroid ? t('Ce téléphone') : 'iPhone'} more current={isBeside('settings', 'mic')} onclick={() => open('mic')} />
    <Row icon="wave" label={t('Transcription vocale')} sub={speech.now?.state === 'unsupported' ? t('Impossible sur ce téléphone') : speech.coming ? t('Le modèle se télécharge') : speech.missing ? t('Modèle à télécharger') : speech.now?.writes ? t('Sans distinguer les voix') : t('Faite sur ce téléphone')} more current={isBeside('settings', 'transcription')} onclick={() => open('transcription')} />
    <Row icon="speaker" label={t('Conserver l’audio')} sub={t('Sur ce téléphone seulement')} checked={!!settings?.privacy.keep_meeting_audio} disabled={!settings} onclick={() => void save((s) => (s.privacy.keep_meeting_audio = !s.privacy.keep_meeting_audio))} />
    <Row icon="clock" label={t('Rappel avant une réunion')} sub={t('Quelques minutes avant, ici et à votre poignet')} checked={reminded} onclick={() => void remind()} />
    {#if watch.now?.watch}<Row icon="watch" label={t('Montre')} sub={watch.now.watch.app ? t('Ce qu’elle montre, son micro') : t('Khairan n’y est pas installé')} more current={isBeside('settings', 'watch')} onclick={() => open('watch')} />
    {:else if sync.computer}<ReadyRows wrist={false} />{/if}
    <Row icon="info" label={t('Rappel de prévenir')} sub={t('Avant chaque enregistrement')} checked={!!settings?.privacy.consent_reminder} disabled={!settings} onclick={() => void save((s) => (s.privacy.consent_reminder = !s.privacy.consent_reminder))} />
  </div>
  <h2 class="st">Khairan</h2>
  <div class="cd">
    <Row icon="shield" label={t('Confidentialité')} sub={t('Ce qui reste ici, ce qui part')} more current={isBeside('settings', 'privacy')} onclick={() => open('privacy')} />
    <Row icon="info" label={t('À propos et licences')} more current={isBeside('settings', 'about')} onclick={() => open('about')} />
  </div>
{/if}

<style>
  .first { margin-top: 14px; }
  .text { padding: 14px 16px; }
  .text p { margin: 0; border: 0; font-size: 1.55rem; line-height: 1.45; color: var(--text-2); }
  .text p + p { margin-top: 10px; }
  .text b { color: var(--text); }
  .dot { width: 30px; height: 30px; border-radius: 50%; border: 1px solid var(--line-strong); }
  .said { margin-top: 13px; }
  .ok { display: grid; color: var(--accent-text); }
</style>
