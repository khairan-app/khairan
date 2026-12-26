<script lang="ts">
  // The page of the meeting being recorded, above the whole app. Closed by the arrow or by back, the recording goes on.
  import { onMount, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import type { Meeting, Note } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { fit } from '../fit';
  import { keepFocus } from '../focus';
  import { meetingTitle } from '../meetingActions';
  import { openLayer, shownLayers } from '../nav.svelte';
  import { second } from '../numbers';
  import { goOnRecording, markMoment, pauseRecording, rec, stopRecording } from '../recording.svelte';
  import { isAndroid, screen } from '../system.svelte';
  import Ico from './Ico.svelte';
  import LiveText from './LiveText.svelte';
  import MeetingNotes from './MeetingNotes.svelte';
  import RecordingSheet from './RecordingSheet.svelte';
  import Wave from './Wave.svelte';

  let { meeting: m }: { meeting: Meeting } = $props();
  type Part = 'notes' | 'text' | 'ask';
  const PARTS: { id: Part; name: string }[] = $derived([
    { id: 'notes', name: t('Notes') },
    { id: 'text', name: t('En direct') },
    { id: 'ask', name: t('Demander') },
  ]);
  let part = $state<Part>('notes');
  let notes = $state.raw<Note[]>([]);
  const aside = $derived(!!rec.state?.aside);
  let typed = $state('');
  /** When the first letter of the note being typed was: its place in the meeting. */
  let begun: Pick<Note, 'ts' | 'at_s' | 'private'> | null = null;
  $effect(() => {
    if (!typed.trim()) begun = null;
    else begun ??= untrack(() => ({ ts: new Date().toISOString(), at_s: rec.seconds, private: aside }));
  });
  let page: HTMLElement | undefined = $state();
  let about = $state(false);
  const cut = $derived(rec.state?.interrupted ?? null);
  const left = $derived(rec.state?.space_left_s ?? null);
  /** The lowest of the layers. */
  const under = $derived(shownLayers.count > 1);
  let reached = false;
  $effect(() => {
    if (under || reached) return;
    reached = true;
    page?.focus({ preventScroll: true });
  });
  const project = $derived(projectName(projects.list, m.project_id));

  function layer(node: HTMLElement) {
    document.getElementById('layers')?.append(node);
    return { destroy: () => node.remove() };
  }
  let seq = 0;
  async function readNotes() {
    const my = ++seq;
    const d = await api.getMeeting(m.id).catch(() => null);
    if (d && my === seq) notes = d.notes;
  }
  onMount(() => {
    const back = keepFocus();
    const off = openLayer(() => (rec.open = false));
    void readNotes();
    const offs = [off, onEvent('steno://notes', (e) => void (e.meeting_id === m.id && readNotes()))];
    return () => {
      offs.forEach((o) => o());
      back();
      // An iPhone does not say that a field was left when it goes away with its page.
      void add();
    };
  });

  async function add() {
    const text = typed.trim();
    const at = begun;
    if (!text || !at) return;
    typed = '';
    try {
      await api.restoreNote(m.id, { text, kind: 'text', source: 'user', ...at });
    } catch (e) {
      typed = text;
      begun = at;
      toastError(e);
    }
  }
  function key(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.isComposing) return;
    e.preventDefault();
    void add();
  }
  async function stop() {
    // What is typed is part of the meeting.
    await add();
    await stopRecording();
  }
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const rise = (node: HTMLElement) => ({ duration: reduced ? 0 : 300, easing: cubicOut, css: (_: number, u: number) => `transform: translateY(${u * node.offsetHeight}px)` });
  const why = $derived(
    cut &&
      {
        call: t('Un appel a pris le micro à {time}.', { time: second(cut.at_s) }),
        app: t('Une autre app a pris le micro à {time}.', { time: second(cut.at_s) }),
        microphone: t('Le micro s’est arrêté à {time}.', { time: second(cut.at_s) }),
      }[cut.reason],
  );
</script>

<div class="cover" use:layer inert={under} transition:rise>
  <div bind:this={page} class="page" role="dialog" aria-label={t('Enregistrement en cours')} tabindex="-1" data-scroll data-recording>
    <div class="head">
      <button type="button" class="rb tap" aria-label={t('Réduire l’enregistrement')} onclick={() => (rec.open = false)}><Ico name="chevdown" size={21} stroke={1.9} /></button>
      <span class="what" class:paused={rec.paused} role="status">
        {#if rec.closing}{t('Fin de l’enregistrement…')}{:else if rec.paused}<Ico name="pause" size={17} stroke={2.4} />{t('En pause')}{:else}<i></i>{t('Enregistrement')}{/if}
      </span>
      <button type="button" class="cp acc tap about" aria-label={t('À propos de cette réunion')} onclick={() => (about = true)}>
        {#if m.confidential}<Ico name="lock" size={15} stroke={1.8} />{/if}{#if project}<Ico name="project" size={15} stroke={1.8} /><span>{project}</span>{:else}<Ico name="dots" size={18} stroke={2} />{/if}
      </button>
    </div>
    <h1 class="t1 inner">{meetingTitle(m)}</h1>
    {#if !screen.keyboard}
      <p class="clock" class:paused={rec.paused} role="timer" aria-label={t('Durée enregistrée')}>{second(rec.seconds)}</p>
      <Wave />
      {#if why}
        <div class="inf warn" role="alert"><Ico name={cut?.reason === 'call' ? 'phone' : 'warn'} size={19} stroke={1.7} /><p><b>{why}</b> {t('Ce qui précède est gardé. L’enregistrement ne reprend que si vous le demandez.')}</p></div>
      {:else if left != null}
        <div class="inf warn" role="alert"><Ico name="warn" size={19} stroke={1.7} /><p><b>{t('Il reste peu de place : environ {n} min d’enregistrement.', { n: Math.max(1, Math.floor(left / 60)) })}</b> {t('Khairan s’arrêtera avant que le téléphone soit plein, et gardera tout ce qui précède.')}</p></div>
      {:else}
        <p class="mic"><Ico name="mic" size={15} stroke={1.7} />{aside ? t('Aparté en cours : jamais lu par une IA') : isAndroid ? t('Micro du téléphone, continue écran verrouillé') : t('Micro de l’iPhone, continue écran verrouillé')}</p>
      {/if}
      <div class="seg3" role="tablist">
        {#each PARTS as p (p.id)}<button type="button" role="tab" aria-selected={part === p.id} onclick={() => (part = p.id)}>{p.name}</button>{/each}
      </div>
    {/if}
    {#if part === 'notes'}
      {#if notes.length}<div class="cd"><MeetingNotes meeting={m.id} {notes} /></div>{/if}
      <label class="boxed new"><textarea class="inp" rows="1" bind:value={typed} use:fit={typed} placeholder={t('Noter quelque chose…')} aria-label={t('Noter quelque chose…')} enterkeyhint="done" onkeydown={key} onblur={() => void add()}></textarea></label>
      <div class="two">
        <button type="button" class="bt" disabled={rec.asking} onclick={() => void markMoment()}><Ico name="flag" size={18} stroke={1.8} />{t('Marquer')}</button>
        <button type="button" class="bt" class:lit={aside} aria-pressed={aside} onclick={() => void api.setAside(!aside).catch(toastError)}><Ico name="hand" size={18} stroke={1.8} />{t('Aparté')}</button>
      </div>
    {:else if part === 'text'}
      <LiveText meeting={m.id} />
    {:else}
      <p class="pp none">{t('Poser une question à l’IA pendant une réunion viendra avec un ordinateur relié. Rien ne part d’ici pour l’instant.')}</p>
    {/if}
  </div>
  {#if !screen.keyboard}
    <div class="ends">
      {#if rec.paused}
        <button type="button" class="bt big pri" disabled={rec.asking} onclick={() => void goOnRecording()}><Ico name="mic" size={20} stroke={1.8} />{t('Reprendre')}</button>
      {:else}
        <button type="button" class="bt big" disabled={rec.asking || rec.closing} onclick={() => void pauseRecording()}><Ico name="pause" size={20} stroke={2} />{t('Pause')}</button>
      {/if}
      <button type="button" class="bt big red" disabled={rec.asking || rec.closing} onclick={() => void stop()}><i class="square"></i>{t('Arrêter')}</button>
    </div>
  {/if}
</div>
{#if about}<RecordingSheet meeting={m} onclose={() => (about = false)} />{/if}

<style>
  .cover { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); }
  .page { flex: 1; min-height: 0; overflow: hidden auto; overscroll-behavior: contain; padding-bottom: 24px; outline: none; }
  .head { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 11px; padding: calc(var(--safe-t) + 4px) var(--side) 6px 14px; background: var(--bg); }
  .what { flex: 1; display: flex; align-items: center; gap: 9px; min-width: 0; font-size: 1.3rem; font-weight: 600; letter-spacing: 0.09em; text-transform: uppercase; color: var(--live-text); }
  :global(.xl) .what { font-size: min(1.3rem, 5vw); }
  .what.paused { color: var(--warn-text); }
  .what i { flex: none; width: 11px; height: 11px; border-radius: 50%; background: var(--live-solid); box-shadow: 0 0 0 4px var(--live-soft); }
  .about { justify-content: center; min-width: 40px; min-height: 30px !important; max-width: 45%; }
  .clock { padding: 10px var(--side) 0; font: 300 min(7.4rem, 21vw) / 1.1 var(--font-display); letter-spacing: -0.045em; font-variant-numeric: tabular-nums; }
  .clock.paused { color: var(--text-2); }
  .mic { display: flex; align-items: center; gap: 8px; margin-top: 12px; padding: 0 var(--side); font-size: 1.45rem; line-height: 1.4; color: var(--text-2); }
  .mic :global(.icon) { flex: none; }
  .warn { background: var(--warn-soft); }
  .warn > :global(.icon) { color: var(--warn-text); }
  .warn b { font-weight: 600; }
  .seg3 { display: grid; grid-template-columns: repeat(3, minmax(min-content, 1fr)); margin: 16px var(--side) 13px; padding: 3px; border-radius: 12px; background: var(--surface-3); }
  .seg3 button { min-height: var(--touch); padding: 4px 2px !important; border-radius: 9.5px; text-align: center !important; font-size: min(1.5rem, 7.2vw) !important; font-weight: 500 !important; color: var(--text-2) !important; }
  .seg3 [aria-selected='true'] { background: var(--surface) !important; color: var(--text) !important; font-weight: 600 !important; box-shadow: 0 1px 3px rgba(0, 0, 0, 0.13); }
  .new { margin-top: 13px; }
  .inp { display: block; resize: none; line-height: 1.4; max-height: 26vh; }
  /* Side by side, or one under the other when their words need the width. */
  .two { display: flex; flex-wrap: wrap; gap: 10px; margin: 12px var(--side) 0; }
  .two .bt { flex: 1 1 40%; }
  .lit { background: var(--accent-soft-2) !important; border-color: var(--accent) !important; color: var(--accent-text) !important; }
  .none { padding-top: 14px; text-align: center; }
  .ends { display: grid; grid-template-columns: 1fr 1fr; gap: 11px; padding: 12px var(--side) calc(var(--safe-b) + 14px); border-top: 1px solid var(--line-strong); background: var(--bg); }
  :global(.xl) .ends { grid-template-columns: minmax(0, 1fr); }
  .square { width: 13px; height: 13px; border-radius: 2px; background: currentColor; }
</style>
