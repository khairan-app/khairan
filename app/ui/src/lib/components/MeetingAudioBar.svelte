<script lang="ts">
  // Kept meeting audio (D-004) on the meeting page: the switch while the meeting is planned or
  // being listened to, then the player (play/pause, ±5 s, speed), its size and « Supprimer l'audio ».
  import { api } from '../api';
  import type { Meeting, MeetingAudio } from '../types';
  import { confirmDialog, toast, toastError } from '../ui.svelte';
  import { onDestroy } from 'svelte';
  import { audioSize, audioTime, clockTime, player } from '../audioPlayer.svelte';
  import { i18n, t } from '../i18n.svelte';
  import Icon from './Icon.svelte';
  import KeepAudioSwitch from './KeepAudioSwitch.svelte';

  let { meeting, audio, changed }: { meeting: Meeting; audio: MeetingAudio; changed: (a: MeetingAudio) => void } = $props();

  const SPEEDS = [0.75, 1, 1.25, 1.5, 2];
  let el = $state<HTMLAudioElement | undefined>();
  let src = $state<string | null>(null);
  let playing = $state(false);
  let current = $state(0);
  let speed = $state(1);
  let failed = $state(false);

  // The address is asked once per kept file (a new file after a resume gets a new one).
  $effect(() => {
    const id = meeting.id;
    const kept = audio.state === 'kept';
    void audio.bytes;
    src = null;
    failed = false;
    if (!kept) return;
    let cancelled = false;
    api.meetingAudioUrl(id).then((u) => {
      if (!cancelled) src = u;
    }).catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  // "Play from here", asked by a sentence: the moment of the recording, minus the asides cut.
  let lastAsk = 0;
  $effect(() => {
    const ask = player.ask;
    if (!ask || ask.n === lastAsk || !el || !src) return;
    lastAsk = ask.n;
    el.currentTime = Math.min(audioTime(ask.t, audio.cuts), audio.duration_s || Infinity);
    void el.play().catch(() => (failed = true));
  });

  $effect(() => {
    if (el) el.playbackRate = speed;
  });

  // Shared with the transcript panel, whose play/pause button drives this same element.
  $effect(() => {
    player.ready = !!src;
    player.playing = playing;
    player.current = current;
  });
  let lastToggle = player.toggle;
  $effect(() => {
    const n = player.toggle;
    if (n === lastToggle) return;
    lastToggle = n;
    toggle();
  });
  onDestroy(() => {
    player.ready = false;
    player.playing = false;
    player.current = 0;
  });

  function toggle() {
    if (!el) return;
    if (el.paused) void el.play().catch(() => (failed = true));
    else el.pause();
  }
  function skip(by: number) {
    if (!el) return;
    el.currentTime = Math.max(0, Math.min(el.currentTime + by, audio.duration_s || el.duration || 0));
  }

  async function setKeep(on: boolean) {
    try {
      changed(await api.setKeepAudio(meeting.id, on));
    } catch (e) {
      toastError(e);
    }
  }

  async function remove() {
    if (!(await confirmDialog({
      title: t('Supprimer l’audio de cette réunion ?'),
      message: t('L’audio conservé est supprimé définitivement de cet ordinateur. La transcription et le compte rendu restent.'),
      confirm: t('Supprimer l’audio'),
      danger: true,
    }))) return;
    el?.pause();
    try {
      changed(await api.setKeepAudio(meeting.id, false));
      toast(t('Audio supprimé.'));
    } catch (e) {
      toastError(e);
    }
  }
</script>

{#if !meeting.confidential && (meeting.status === 'planned' || meeting.status === 'live') && audio.state !== 'kept'}
  <div class="audiobar">
    <KeepAudioSwitch on={audio.state === 'on'} change={setKeep} />
  </div>
{:else if audio.state === 'kept'}
  <div class="audiobar player" role="group" aria-label={t('Audio de la réunion')}>
    <audio
      bind:this={el}
      src={src ?? undefined}
      preload="metadata"
      onplay={() => (playing = true)}
      onpause={() => (playing = false)}
      onended={() => (playing = false)}
      ontimeupdate={() => (current = el?.currentTime ?? 0)}
      onerror={() => src && (failed = true)}
    ></audio>
    <button class="btn sm icon primary" onclick={toggle} disabled={!src} aria-label={playing ? t('Pause') : t('Lecture')} title={playing ? t('Pause') : t('Lecture')}>
      <Icon name={playing ? 'pause' : 'play'} size={14} />
    </button>
    <button class="btn sm ghost step" onclick={() => skip(-5)} disabled={!src} title={t('Reculer de 5 secondes')}>−5 s</button>
    <button class="btn sm ghost step" onclick={() => skip(5)} disabled={!src} title={t('Avancer de 5 secondes')}>+5 s</button>
    <span class="tnum small time">{clockTime(current)} / {clockTime(audio.duration_s)}</span>
    <select class="speed chevron" bind:value={speed} aria-label={t('Vitesse de lecture')}>
      {#each SPEEDS as s (s)}<option value={s}>{new Intl.NumberFormat(i18n.lang === 'en' ? 'en' : 'fr').format(s)}×</option>{/each}
    </select>
    <span class="grow small muted hint">
      {#if failed}{t('Lecture impossible.')}{:else}{t('Cliquez une phrase pour l’écouter.')}{/if}
    </span>
    <span class="small muted tnum" title={t('Place occupée sur le disque')}><Icon name="speaker" size={13} /> {audioSize(audio.bytes, i18n.lang)}</span>
    <!-- A narrow bar shows the trash alone, so that the controls stay on one line (#1252). -->
    <button class="btn sm ghost delete" onclick={remove} aria-label={t('Supprimer l’audio')} title={t('Supprimer l’audio')}><Icon name="trash" size={13} /><span>{t('Supprimer l’audio')}</span></button>
  </div>
{:else if audio.state === 'on'}
  <p class="audiobar small muted"><Icon name="speaker" size={13} /> {t('Audio en cours de conservation…')}</p>
{:else if audio.state === 'failed'}
  <div class="audiobar small">
    <Icon name="warn" size={13} />
    <span class="grow">{t('L’audio n’a pas pu être conservé : {reason}', { reason: audio.error ?? '' })}</span>
    <button class="btn sm ghost" onclick={() => setKeep(false)}>{t('Masquer')}</button>
  </div>
{/if}

<style>
  .audiobar { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 10px; margin-top: 8px; color: var(--text-2); }
  .audiobar :global(.icon) { flex: none; }
  .player { gap: 4px 6px; padding: 6px 10px; border-radius: var(--radius); background: var(--surface-2); container: player / inline-size; }
  .time { min-width: 92px; }
  .speed { border: 1px solid var(--line); border-radius: 6px; background-color: var(--surface); color: inherit; font: inherit; font-size: var(--fs-meta); height: 26px; padding: 0 18px 0 6px; --chevron-inset: 4px; }
  /* Two tight lines of text are no taller than a button: the bar stays one line high. */
  .hint { flex: 1 1 100px; min-width: 100px; line-height: 1.2; }
  .delete { min-width: 28px; }
  /* Room for the hint in two lines, with wider fonts too (Linux) and a recording of over an hour. */
  @container player (max-width: 679px) {
    .delete span { display: none; }
    .step, .delete { padding-inline: 6px; }
    .time { min-width: 0; }
  }
  p.audiobar { gap: 6px; }
</style>
