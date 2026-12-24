<script lang="ts">
  // The sound of a meeting recorded by this phone, as long as it is there: until its text is written, or for good when
  // the user keeps it. It is read here and goes nowhere.
  import { onEvent, api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Meeting } from '../../lib/types';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import { second } from '../numbers';
  import { rec } from '../recording.svelte';
  import Ico from './Ico.svelte';

  let { meeting: m, raw = false }: { meeting: Meeting; raw?: boolean } = $props();
  let kept = $state(false);
  const there = $derived((kept || raw) && !m.confidential);
  let open = $state(false);
  let address = $state<string | null>(null);
  let el = $state<HTMLAudioElement>();
  let playing = $state(false);
  let at = $state(0);
  let length = $state(0);

  $effect(() => {
    const id = m.id;
    const read = () => void api.getMeetingAudio(id).then((a) => id === m.id && (kept = a.state === 'kept'), () => {});
    read();
    return onEvent('steno://meetings', read);
  });
  // What was being heard was erased or replaced; a recording has the phone to itself.
  $effect(() => {
    if (there && !rec.meeting) return;
    open = false;
    playing = false;
  });
  async function listen() {
    try {
      address = await api.meetingAudioUrl(m.id);
      open = true;
      queueMicrotask(() => void toggle());
    } catch (e) {
      toastError(e);
    }
  }
  async function toggle() {
    if (!el) return;
    if (!el.paused) return el.pause();
    await el.play().catch(() => toast(t('Lecture impossible.'), 'err'));
  }
  async function remove() {
    const sure = await confirmDialog({
      title: t('Supprimer l’audio de cette réunion ?'),
      message: t('Le son est effacé de ce téléphone. La transcription et le compte rendu restent.'),
      confirm: t('Supprimer l’audio'),
      danger: true,
    });
    if (!sure) return;
    try {
      await api.setKeepAudio(m.id, false);
      kept = false;
      toast(t('Audio supprimé.'));
    } catch (e) {
      toastError(e);
    }
  }
</script>

{#if there && !rec.meeting}
  {#if open}
    <div class="player" role="group" aria-label={t('Audio de la réunion')}>
      <audio
        bind:this={el}
        src={address}
        preload="metadata"
        onplay={() => (playing = true)}
        onpause={() => (playing = false)}
        ontimeupdate={() => (at = el?.currentTime ?? 0)}
        ondurationchange={() => (length = el && Number.isFinite(el.duration) ? el.duration : 0)}
      ></audio>
      <button type="button" class="play" aria-label={playing ? t('Pause') : t('Lecture')} onclick={() => void toggle()}><Ico name={playing ? 'pause' : 'play'} size={20} stroke={2} /></button>
      <input type="range" min="0" max={Math.max(1, length)} step="1" value={at} aria-label={t('Moment de l’enregistrement')} aria-valuetext={second(at)} style:--at="{length ? (at / length) * 100 : 0}%" oninput={(e) => el && (el.currentTime = at = Number(e.currentTarget.value))} />
      <span class="time">{second(at)} / {second(length)}</span>
      {#if kept}<button type="button" class="off tap" onclick={() => void remove()}>{t('Supprimer l’audio')}</button>{/if}
    </div>
  {:else}
    <button type="button" class="bt sm tap" onclick={() => void listen()}><Ico name="play" size={18} stroke={1.8} />{t('Écouter')}</button>
  {/if}
{/if}

<style>
  .player { display: grid; grid-template-columns: var(--touch) minmax(0, 1fr) auto; align-items: center; gap: 4px 11px; width: 100%; margin-top: 9px; padding: 8px 14px 8px 8px; border: 1px solid var(--line); border-radius: 15px; background: var(--surface); }
  .play { display: grid; place-items: center; width: var(--touch); height: var(--touch); border-radius: 50%; background: var(--accent); color: var(--accent-ink); }
  .time { font-size: 1.35rem; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .off { grid-column: 2 / -1; justify-self: start; min-height: 32px; font-size: 1.4rem; color: var(--live-text); }
  :global(.xl) .time { grid-column: 2 / -1; }
  input { width: 100%; height: var(--touch); margin: 0; background: transparent; appearance: none; }
  input::-webkit-slider-runnable-track { height: 5px; border-radius: 9px; background: linear-gradient(90deg, var(--accent) var(--at), var(--surface-3) var(--at)); }
  input::-webkit-slider-thumb { width: 20px; height: 20px; margin-top: -7.5px; border-radius: 50%; background: var(--accent); appearance: none; }
</style>
