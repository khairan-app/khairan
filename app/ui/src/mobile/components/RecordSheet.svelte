<script lang="ts">
  // Before a recording: which meeting, in which project, confidential or not. Only its button starts anything.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { i18n, t } from '../../lib/i18n.svelte';
  import { prefs } from '../../lib/prefs.svelte';
  import { pickable, projectName, projects } from '../../lib/projects.svelte';
  import type { Meeting, UpcomingEvent } from '../../lib/types';
  import { selectDialog } from '../../lib/ui.svelte';
  import { readClock } from '../clock.svelte';
  import { meetingTitle } from '../meetingActions';
  import { microphone, openAppSettings, recordingRoom } from '../native';
  import { push } from '../nav.svelte';
  import { writeNote } from '../noteActions';
  import { time } from '../numbers';
  import { rec, startRecording } from '../recording.svelte';
  import { isSecretProject } from '../secret.svelte';
  import { sheets } from '../sheets.svelte';
  import { readSpeech, speech } from '../speech.svelte';
  import { sync } from '../sync.svelte';
  import { usualLanguage, written } from '../textLanguage.svelte';
  import { whereItGoes } from '../syncWords';
  import { isAndroid } from '../system.svelte';
  import { choices, eventChoice, meetingChoice, type Choice } from '../toRecord';
  import Ico from './Ico.svelte';
  import LanguageRow from './LanguageRow.svelte';
  import Notice from './Notice.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let { meeting, event }: { meeting?: Meeting; event?: UpcomingEvent } = $props();
  // svelte-ignore state_referenced_locally (the sheet is for one meeting)
  const asked = meeting ? meetingChoice(meeting) : event ? eventChoice(event) : null;
  let offered = $state.raw<Choice[]>(asked ? [asked] : []);
  /** `null`: another meeting. */
  let chosen = $state.raw<Choice | null>(asked);
  let touched = false;
  let name = $state('');
  let project = $state<number | null>(asked?.meeting?.project_id ?? null);
  let confidential = $state(false);
  /** `null`: the usual one. */
  let language = $state<string | null>(null);
  let denied = $state(false);
  /** Seconds of sound this phone has room for. */
  let left = $state<number | null>(null);
  const full = $derived(left !== null && left < 60);
  const closed = $derived(isSecretProject(project) || !!chosen?.meeting?.confidential);
  const close = () => (sheets.record = null);
  const nameOf = (c: Choice) => (c.meeting ? meetingTitle(c.meeting) : c.event?.title || t('Sans titre'));
  const when = (c: Choice) => [`${time(c.at)}${c.until ? ` – ${time(c.until)}` : ''}`, c.event?.location].filter(Boolean).join(', ');

  /** The user may be back from the settings, with the microphone allowed or some space made. */
  function look() {
    void recordingRoom().then((s) => (left = s), () => {});
    if (denied) void microphone(false).then((now) => (denied = now !== 'granted'), () => {});
  }
  onMount(() => {
    void readSpeech();
    look();
    void api.upcoming(1).then((u) => {
      offered = choices(u, readClock(), asked);
      if (!touched && !chosen && offered.length) choose(offered[0], false);
    }, () => {});
    const shown = () => document.visibilityState === 'visible' && look();
    document.addEventListener('visibilitychange', shown);
    return () => document.removeEventListener('visibilitychange', shown);
  });
  function choose(c: Choice | null, byHand = true) {
    touched ||= byHand;
    chosen = c;
    project = c?.meeting?.project_id ?? null;
  }
  async function pickProject() {
    const v = await selectDialog({
      title: t('Projet'),
      label: t('Projet'),
      value: String(project ?? ''),
      options: [{ value: '', label: t('Aucun') }, ...pickable(projects.list, project).map((p) => ({ value: String(p.id), label: p.name }))],
    });
    if (v !== null) project = v ? Number(v) : null;
  }
  async function start() {
    const done = await startRecording({ meeting: chosen?.meeting, event: chosen?.event, title: chosen ? nameOf(chosen) : name, project, confidential: confidential || closed, language: written.choosable ? language : null });
    denied = done === 'denied';
    if (done === 'started') close();
  }
</script>

<Sheet title={t('Enregistrer une réunion')} onclose={close} closeButton>
  {#if speech.now?.state === 'unsupported'}
    <Notice
      icon="phonedev"
      title={t('Ce téléphone ne peut pas écrire le texte d’une réunion')}
      text={t('Il n’est pas assez récent, et le son ne part jamais ailleurs. Khairan n’enregistre donc pas de réunion ici. Tout le reste marche.')}
    />
    <div class="cd instead">
      <Row icon="pencil" label={t('Prendre des notes')} sub={t('Dans une note, pendant la réunion')} onclick={() => (close(), writeNote())} />
    </div>
    {#if sync.computer}<div class="inf"><Ico name="laptop" size={19} /><p>{t('Votre ordinateur peut l’enregistrer : posé dans la pièce, il écoute par son micro.')}</p></div>{/if}
  {:else if denied}
    <Notice
      icon="mic"
      bad
      title={t('Khairan n’a pas accès au micro')}
      text={isAndroid
        ? t('Rien n’a été enregistré. Autorisez le micro dans les réglages du téléphone, puis revenez ici : la réunion est encore prête.')
        : t('Rien n’a été enregistré. Autorisez le micro dans les réglages de l’iPhone, puis revenez ici : la réunion est encore prête.')}
    >
      <button type="button" class="bt big pri wide" onclick={() => void openAppSettings()}>{isAndroid ? t('Ouvrir les réglages du téléphone') : t('Ouvrir les réglages de l’iPhone')}</button>
      <button type="button" class="bt big wide" onclick={() => (close(), writeNote())}><Ico name="notes" size={19} stroke={1.8} />{t('Prendre des notes à la place')}</button>
    </Notice>
  {:else}
    <div class="cd" role="radiogroup" aria-label={t('Réunion')}>
      {#each offered as c (c.key)}
        <button type="button" class="rw which" class:on={chosen?.key === c.key} role="radio" aria-checked={chosen?.key === c.key} onclick={() => choose(c)}>
          <i><Ico name="calendar" size={19} stroke={1.8} /></i><span><b>{nameOf(c)}</b><small>{when(c)}</small></span>{#if chosen?.key === c.key}<Ico name="check" size={20} stroke={2.2} />{/if}
        </button>
      {/each}
      {#if chosen}
        <button type="button" class="rw which" role="radio" aria-checked="false" onclick={() => choose(null)}>
          <i><Ico name="pencil" size={19} stroke={1.8} /></i><span><b>{t('Une autre réunion')}</b><small>{t('Donnez-lui un nom, ou plus tard')}</small></span>
        </button>
      {:else}
        <label class="rw which on">
          <i><Ico name="pencil" size={19} stroke={1.8} /></i><input class="inp" bind:value={name} placeholder={t('Son nom, ou plus tard')} aria-label={t('Nom de la réunion')} enterkeyhint="done" onkeydown={(e) => e.key === 'Enter' && !e.isComposing && e.currentTarget.blur()} autocomplete="off" lang={i18n.lang} />
        </label>
      {/if}
    </div>
    <div class="cd">
      <Row icon="project" label={t('Projet')} value={projectName(projects.list, project) ?? t('Aucun')} more onclick={() => void pickProject()} />
      <LanguageRow value={language ?? usualLanguage(project)} onchoose={(code) => (language = code)} />
      <Row icon="lock" label={t('Confidentielle')} sub={closed ? t('Comme son projet, ou comme elle a été prévue') : t('Rien ne quitte ce téléphone')} checked={confidential || closed} disabled={closed} onclick={() => (confidential = !confidential)} />
    </div>
    {#if prefs.consentReminder}
      <div class="inf"><Ico name="info" size={19} /><p>{t('Prévenez les personnes présentes que la réunion est enregistrée, et demandez leur accord.')}</p></div>
    {/if}
    {#if speech.missing}
      <button type="button" class="inf model" onclick={() => (close(), push({ kind: 'settings', part: 'transcription' }))}>
        <Ico name="download" size={19} /><p>{speech.coming ? t('Le modèle qui écrit le texte se télécharge. Vous pouvez enregistrer : le texte viendra après.') : t('Le modèle qui écrit le texte n’est pas encore là. Vous pouvez enregistrer, et le télécharger ensuite.')}</p>
      </button>
    {/if}
    {#if full}
      <div class="inf warn" role="alert"><Ico name="warn" size={19} /><p><b>{t('Il n’y a plus de place sur ce téléphone.')}</b> {t('Libérez-en pour enregistrer une réunion.')}</p></div>
    {:else if left !== null && left < 1800}
      <div class="inf warn"><Ico name="warn" size={19} /><p>{t('Il reste peu de place : environ {n} min d’enregistrement.', { n: Math.floor(left / 60) })}</p></div>
    {/if}
    <button type="button" class="bt big pri wide" data-start disabled={rec.asking || full} onclick={() => void start()}><Ico name="mic" size={20} stroke={1.8} />{t('Démarrer l’enregistrement')}</button>
    <p class="pp foot">{confidential || closed ? t('Ni le son, ni le texte, ni vos notes ne quittent ce téléphone.') : whereItGoes(sync.status)}</p>
  {/if}
</Sheet>

<style>
  .which { color: var(--accent-text) !important; }
  .which span, .which input { color: var(--text); }
  .which.on { background: var(--accent-soft) !important; }
  label.which { grid-template-columns: 30px minmax(0, 1fr); }
  .inp { font-size: 1.65rem !important; }
  .instead { margin-top: 22px; }
  .model { margin: 14px var(--side) 0 !important; width: calc(100% - 2 * var(--side)); padding: 12px 14px !important; background: var(--accent-soft) !important; text-align: left; }
  .warn { background: var(--warn-soft); }
  .warn > :global(.icon) { color: var(--warn-text); }
  .foot { margin: 14px 12px 0 !important; text-align: center; font-size: 1.45rem; }
</style>
