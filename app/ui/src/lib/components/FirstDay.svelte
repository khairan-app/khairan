<script lang="ts">
  // The first day (#1317): while Khairan holds no note and no meeting, the home screen says where
  // to start. Nothing here listens or asks for a permission without a click.
  import { onDestroy, tick } from 'svelte';
  import { api } from '../api';
  import { navigate } from '../router.svelte';
  import { ADD_CALENDAR } from '../settingsIndex';
  import { EXAMPLE_PATH } from '../example/id';
  import { pickRecording } from '../recordingImport.svelte';
  import { pickTranscript } from '../transcriptImport.svelte';
  import { toastError } from '../ui.svelte';
  import { t } from '../i18n.svelte';
  import Icon from './Icon.svelte';

  let {
    calendar,
    onwrite,
    onhide,
    onrecheck,
  }: {
    /** `Upcoming.calendar`: `unknown` and `denied` leave something to allow, `none` (Linux) a calendar to add. */
    calendar: string | undefined;
    onwrite: () => void;
    onhide: () => void;
    /** Reads the calendar's state again (`calendar` follows). */
    onrecheck: () => Promise<void>;
  } = $props();

  const canConnect = $derived(calendar === 'unknown' || calendar === 'denied' || calendar === 'none');
  let writeButton: HTMLButtonElement | undefined = $state();
  let exampleButton: HTMLButtonElement | undefined = $state();
  export function focusExample() {
    exampleButton?.focus();
  }

  // The permission request only reaches the audio sidecar: macOS shows its prompt afterwards and
  // the user may take a while to answer. Read again every second, for up to a minute (as on the
  // Meetings screen).
  let watch = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function stopWatch() {
    watch++;
    clearTimeout(timer);
  }
  onDestroy(stopWatch);
  function watchCalendar() {
    stopWatch();
    const my = watch;
    const before = calendar;
    let left = 60;
    const next = () => {
      timer = setTimeout(async () => {
        await onrecheck();
        if (my !== watch) return;
        if (calendar === before) {
          if (--left > 0) next();
          return;
        }
        // The entry left with the focus on it: on to the first one.
        await tick();
        if (!canConnect && document.activeElement === document.body) writeButton?.focus();
      }, 1000);
    };
    next();
  }
  async function connectCalendar() {
    if (calendar === 'none') return navigate(ADD_CALENDAR);
    try {
      // Once denied, macOS never asks again: only System Settings can turn access back on.
      if (calendar === 'denied') await api.openPermissionSettings('calendar');
      else await api.requestPermission('calendar');
      watchCalendar();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<section class="card start" aria-labelledby="start-h">
  <div class="head">
    <h2 id="start-h">{t('Pour commencer')}</h2>
    <button class="btn ghost sm" onclick={onhide}>{t('Masquer')}</button>
  </div>
  <p class="lead">{t('Quand vous le lui demandez, Khairan écoute votre réunion et en écrit la transcription sur votre ordinateur.')}</p>
  <ul>
    <li>
      <button class="btn" bind:this={exampleButton} onclick={() => navigate(EXAMPLE_PATH)} aria-describedby="start-example"><Icon name="meetings" size={14} />{t('Voir un exemple de réunion')}</button>
      <p id="start-example">{t('Une réunion inventée, avec son compte rendu et ce qui s’est dit. Rien n’est enregistré.')}</p>
    </li>
    <li>
      <button class="btn" bind:this={writeButton} onclick={onwrite} aria-describedby="start-write"><Icon name="note" size={14} />{t('Écrire une note')}</button>
      <p id="start-write">{t('Une idée ou une chose à retenir, à taper dans le champ ci-dessus.')}</p>
    </li>
    <li>
      <button class="btn" onclick={() => navigate('/live')} aria-describedby="start-listen"><Icon name="mic" size={14} />{t('Écouter une réunion')}</button>
      <p id="start-listen">{t('Ouvre l’écran « En direct ». L’écoute ne commence que lorsque vous la démarrez.')}</p>
    </li>
    <li>
      <span class="pair">
        <button class="btn" onclick={pickRecording} aria-describedby="start-import">{t('Importer un enregistrement…')}</button>
        <button class="btn" onclick={pickTranscript} aria-describedby="start-import">{t('Importer une transcription…')}</button>
      </span>
      <p id="start-import">{t('Une réunion déjà enregistrée, ou déjà transcrite par un autre outil.')}</p>
    </li>
    {#if canConnect}
      <li>
        <button class="btn" onclick={connectCalendar} aria-describedby="start-calendar"><Icon name="calendar" size={14} />{calendar === 'denied' ? t('Autoriser l’accès au calendrier dans les Réglages Système') : t('Afficher les réunions de mon calendrier')}</button>
        <p id="start-calendar">{t('Vos prochaines réunions apparaissent alors dans la journée.')}</p>
      </li>
    {/if}
  </ul>
</section>

<style>
  .start { margin-top: 16px; padding: 14px 16px 16px; }
  .head { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  h2 { margin: 0; font-size: 14px; font-weight: 650; }
  .lead { margin: 4px 0 14px; color: var(--text-2); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr)); gap: 14px 20px; }
  li { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; min-width: 0; }
  li p { margin: 0; font-size: 12px; color: var(--text-2); }
  .pair { display: flex; flex-wrap: wrap; gap: 6px; }
  /* A long label (the system settings one) wraps rather than overflowing. */
  li .btn { height: auto; min-height: 30px; max-width: 100%; white-space: normal; }
</style>
