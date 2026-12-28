<script lang="ts">
  // The page of the meeting being recorded, above the whole app. Closed by the arrow or by back, the recording goes on.
  import { onMount, tick, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import type { Meeting, Note } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { fit } from '../fit';
  import { keepFocus, toField, toPage } from '../focus';
  import { meetingTitle } from '../meetingActions';
  import { openLayer, shownLayers } from '../nav.svelte';
  import { second, secondInWords } from '../numbers';
  import { ask, isOpen, isUnseen, questionsOf, readMeeting, seen, sentenceAt } from '../questions.svelte';
  import { layout } from '../room.svelte';
  import { goOnRecording, markMoment, parts, pauseRecording, rec, showPart, stopRecording, type Part } from '../recording.svelte';
  import { isSecretProject } from '../secret.svelte';
  import { sync } from '../sync.svelte';
  import { answererLine } from '../syncWords';
  import { isAndroid, onceLeft, screen } from '../system.svelte';
  import { meetingLang } from '../textLanguage.svelte';
  import AskField from './AskField.svelte';
  import Asks from './Asks.svelte';
  import Ico from './Ico.svelte';
  import LiveText from './LiveText.svelte';
  import MeetingNotes from './MeetingNotes.svelte';
  import RecordingSheet from './RecordingSheet.svelte';
  import Transcript from './Transcript.svelte';
  import Wave from './Wave.svelte';

  let { meeting: m }: { meeting: Meeting } = $props();
  /** What is said and what is noted, or asked, at the same time: side by side, or on each side of the fold of a phone on a table. */
  const split = $derived(layout.two);
  /** The AI of a linked computer can be asked, or was. Never about something confidential. */
  const asking = $derived(!m.confidential && !isSecretProject(m.project_id) && (!!sync.computer || questionsOf(m.id).length > 0));
  const PARTS: { id: Part; name: string }[] = $derived([
    { id: 'notes', name: t('Notes') },
    ...(split ? [] : [{ id: 'text' as const, name: t('En direct') }]),
    ...(asking ? [{ id: 'ask' as const, name: t('Demander') }] : []),
  ]);
  /** The one shown, or the one beside what is said. */
  const part = $derived.by((): Part => {
    const chosen = split ? parts.beside : parts.one;
    return chosen === 'ask' && !asking ? 'notes' : chosen;
  });
  /** What is said or asked takes the page: the name and the time on one line, the last of it at the bottom, all the buttons below it. */
  const reading = $derived(!split && part !== 'notes');
  /** A question is written where the answers are, and under what is said. */
  const field = $derived(!!sync.answerer && part !== 'notes');
  /** Above the questions, in the place of the microphone. */
  const answering = $derived(part === 'ask' && sync.answerer ? answererLine(sync.answerer, sync.looking) : null);
  let head = $state(0);
  let foot = $state(0);
  $effect(() => {
    if (part === 'ask' && isUnseen(m.id)) seen(m.id);
  });
  /** Worth asking once the meeting has gone on for a while. */
  const LONG_ENOUGH_S = 300;
  const suggested = $derived([
    { name: t('Résumer les 5 dernières minutes'), question: t('Résume les 5 dernières minutes.') },
    { name: t('Ce qui reste à trancher'), question: t('Qu’est-ce qui reste à trancher ?') },
    { name: t('Ce qui me concerne'), question: t('Qu’est-ce qui me concerne ? Ce qu’on m’a demandé, et ce que j’ai dit que je ferais.') },
  ]);
  const isAsked = (question: string) => questionsOf(m.id).some((q) => q.query === question && isOpen(q));
  /** Where a source of an answer is in the transcript. */
  let source = $state.raw<{ at: number[]; lang: string | undefined } | null>(null);
  async function openSource(at: number) {
    try {
      const [ids, lang] = await Promise.all([sentenceAt(m.id, at), meetingLang(m.id, m.project_id)]);
      source = { at: ids, lang };
    } catch (e) {
      toastError(e);
    }
  }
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
  /** Where the window is too low for the whole page, it goes down to what is said, or to the question being written. */
  $effect(() => {
    void [part, screen.keyboard, head, foot];
    if (reading && page) page.scrollTop = page.scrollHeight;
  });
  let about = $state(false);
  const cut = $derived(rec.state?.interrupted ?? null);
  const left = $derived(rec.state?.space_left_s ?? null);
  /** The lowest of the layers. */
  const under = $derived(shownLayers.count > 1);
  // Before the page has it.
  const giveBack = keepFocus();
  let reached = false;
  $effect(() => {
    if (under || reached) return;
    reached = true;
    toPage(page);
  });
  const project = $derived(projectName(projects.list, m.project_id));

  function layer(node: HTMLElement) {
    document.getElementById('layers')?.append(node);
    return { destroy: () => node.remove() };
  }
  let seq = 0;
  async function readNotes() {
    const my = ++seq;
    const d = await readMeeting(m.id).catch(() => null);
    if (d && my === seq) notes = d.notes;
  }
  onMount(() => {
    const off = openLayer(() => (rec.open = false));
    void readNotes();
    const offs = [off, onEvent('steno://notes', (e) => void (e.meeting_id === m.id && readNotes()))];
    return () => {
      offs.forEach((o) => o());
      // Once what is below can be reached again.
      void tick().then(() => giveBack((was) => !was.closest('[inert]')));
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
    // Nothing more to note: the keyboard goes, and what it hid is back.
    if (typed.trim()) void add();
    else (e.currentTarget as HTMLElement).blur();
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

{#snippet quick()}
  <button type="button" class="bt" class:big={split || reading} disabled={rec.asking} onclick={() => void markMoment()}><Ico name="flag" size={18} stroke={1.8} />{t('Marquer')}</button>
  <button type="button" class="bt" class:big={split || reading} class:lit={aside} aria-pressed={aside} onclick={() => void api.setAside(!aside).catch(toastError)}><Ico name="hand" size={18} stroke={1.8} />{t('Aparté')}</button>
{/snippet}
{#snippet tabs()}
  <div class="parts" role="tablist">
    {#each PARTS as p (p.id)}
      <button type="button" role="tab" data-part={p.id} aria-selected={part === p.id} onclick={() => showPart(p.id)}>{p.name}{#if p.id === 'ask' && isUnseen(m.id)}<i class="new"></i><span class="sr-only">{t('Réponse prête')}</span>{/if}</button>
    {/each}
  </div>
{/snippet}

<div class="cover" class:split class:reading use:layer inert={under} transition:rise>
  <div bind:this={page} class="page" role="region" aria-label={t('Enregistrement en cours')} data-scroll={split ? undefined : ''} data-recording data-told style:--foot="{foot}px">
    <div class="above">
      <div class="about" bind:clientHeight={head}>
        <div class="head">
          <button type="button" class="rb tap" aria-label={t('Réduire l’enregistrement')} onclick={() => (rec.open = false)}><Ico name="chevdown" size={21} stroke={1.9} /></button>
          <span class="what" class:paused={rec.paused} role="status">
            {#if rec.closing}{t('Fin de l’enregistrement…')}{:else if rec.paused}<Ico name="pause" size={17} stroke={2.4} />{t('En pause')}{:else}<i></i>{t('Enregistrement')}{/if}
          </span>
          <button type="button" class="cp acc tap of" aria-label={t('À propos de cette réunion')} onclick={() => (about = true)}>
            {#if m.confidential}<Ico name="lock" size={15} stroke={1.8} />{/if}{#if project}<Ico name="project" size={15} stroke={1.8} /><span>{project}</span>{:else}<Ico name="dots" size={18} stroke={2} />{/if}
          </button>
        </div>
        <h1 class="t1 inner">{meetingTitle(m)}</h1>
        {#if !screen.keyboard}
          <p class="clock" class:paused={rec.paused} role="timer"><span aria-hidden="true">{second(rec.seconds)}</span><span class="sr-only">{t('Durée enregistrée')}, {secondInWords(rec.seconds)}</span></p>
          {#if !reading}<div class="wv"><Wave /></div>{/if}
          {#if why}
            <div class="inf warn" role="alert"><Ico name={cut?.reason === 'call' ? 'phone' : 'warn'} size={19} stroke={1.7} /><p><b>{why}</b> {t('Ce qui précède est gardé. L’enregistrement ne reprend que si vous le demandez.')}</p></div>
          {:else if left != null}
            <div class="inf warn" role="alert"><Ico name="warn" size={19} stroke={1.7} /><p><b>{t('Il reste peu de place : environ {n} min d’enregistrement.', { n: Math.max(1, Math.floor(left / 60)) })}</b> {t('Khairan s’arrêtera avant que le téléphone soit plein, et gardera tout ce qui précède.')}</p></div>
          {:else if answering && !aside}
            <p class="mic who" role="status"><span class="led" class:on={answering.on}></span><span>{answering.text}</span></p>
          {:else}
            <p class="mic"><Ico name="mic" size={15} stroke={1.7} />{aside ? t('Aparté en cours : jamais lu par une IA') : isAndroid ? t('Micro du téléphone, continue écran verrouillé') : t('Micro de l’iPhone, continue écran verrouillé')}</p>
          {/if}
          {#if !split}{@render tabs()}{/if}
        {/if}
      </div>
      {#if split || part === 'text'}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls) -->
        <section class="live" aria-label={t('En direct')} tabindex="0" data-scroll onpointerdowncapture={() => (parts.one = 'text')}>
          {#if split}<h2 class="st">{t('En direct')}</h2>{/if}
          <LiveText meeting={m.id} project={m.project_id} />
        </section>
      {/if}
    </div>
    <div class="right">
      {#if split && asking && !screen.keyboard}{@render tabs()}{/if}
      <!-- The two fields are always there: folding the phone loses nothing of what is being typed, nor the keyboard. -->
      <section class="mine" aria-label={t('Notes')} hidden={part !== 'notes'} data-scroll={split ? '' : undefined} onpointerdowncapture={() => showPart('notes')} onfocusincapture={() => showPart('notes')}>
        {#if split && !asking}<h2 class="st">{t('Notes')}</h2>{/if}
        {#if notes.length}<div class="cd"><MeetingNotes meeting={m.id} {notes} /></div>{/if}
        <div class="boxed noted" use:toField><textarea class="inp" rows="1" bind:value={typed} use:fit={typed} placeholder={t('Noter quelque chose…')} enterkeyhint="done" onkeydown={key} onblur={(e) => onceLeft(e.currentTarget, () => void add())}></textarea></div>
        {#if !split}<div class="two">{@render quick()}</div>{/if}
      </section>
      {#if part === 'ask'}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls) -->
        <section class="asks" aria-label={t('Demander')} tabindex="0" data-scroll onpointerdowncapture={() => showPart('ask')}><Asks meeting={m.id} onsource={(at) => void openSource(at)} /></section>
      {/if}
      {#if asking}
        <!-- Under what is said, only the field is about a question: that part stays. -->
        <div class="foot" hidden={!field} bind:clientHeight={foot} onfocusincapture={() => (split ? showPart('ask') : (parts.beside = 'ask'))}>
          {#if part === 'ask' && !sync.answererAway && !screen.keyboard && rec.seconds >= LONG_ENOUGH_S}
            <div class="cps" class:less={questionsOf(m.id).length > 0} role="group" aria-label={t('Questions proposées')}>
              {#each suggested as s (s.name)}<button type="button" class="cp acc tap" disabled={isAsked(s.question)} onclick={() => void ask(m.id, s.question)}>{s.name}</button>{/each}
            </div>
          {/if}
          <div class="put"><AskField meeting={m.id} placeholder={sync.answererAway ? t('Préparer une question…') : part === 'ask' ? t('Votre question…') : t('Demander à Khairan…')} onasked={() => showPart('ask')} /></div>
        </div>
      {/if}
    </div>
  </div>
  <p class="sr-only" aria-live="polite">{asking && isUnseen(m.id) ? t('Réponse prête') : ''}</p>
  {#if !screen.keyboard}
    <div class="ends">
      {#if split || reading}{@render quick()}{/if}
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
{#if source}<Transcript meeting={m.id} read={() => api.getTranscript(m.id, false)} chapters={() => Promise.resolve([])} speakers={[]} at={source.at} lang={source.lang} onclose={() => (source = null)} />{/if}

<style>
  /* A layer of its own: its head stays above its notes, never above a sheet. */
  .cover { position: absolute; inset: 0; isolation: isolate; display: flex; flex-direction: column; background: var(--bg); }
  /* The tabs keep their side, but on a table, where the whole phone is the meeting's. */
  :global(.side) .cover { --w: min(var(--column), var(--room)); left: var(--rail-l); padding-right: var(--rail-r); }
  :global(.side) .cover:not(.split) > * { width: 100%; max-width: var(--column); margin-inline: auto; }
  .page { flex: 1; min-height: 0; overflow: hidden auto; overscroll-behavior: contain; padding-bottom: 24px; outline: none; }
  .head { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 11px; padding: calc(var(--safe-t) + 4px) var(--side) 6px 14px; background: var(--bg); }
  .what { flex: 1; display: flex; align-items: center; gap: 9px; min-width: 0; font-size: min(1.3rem, calc(var(--w) * 0.045)); font-weight: 600; letter-spacing: 0.09em; text-transform: uppercase; color: var(--live-text); }
  .what.paused { color: var(--warn-text); }
  .what i { flex: none; width: 11px; height: 11px; border-radius: 50%; background: var(--live-solid); box-shadow: 0 0 0 4px var(--live-soft); }
  .of { justify-content: center; min-width: 40px; min-height: 30px !important; max-width: 45%; padding: 1px 11px !important; }
  .clock { padding: 10px var(--side) 0; font: 300 min(7.4rem, calc(var(--w) * 0.21), 17vh) / 1.1 var(--font-display); letter-spacing: -0.045em; font-variant-numeric: tabular-nums; }
  .clock.paused { color: var(--text-2); }
  .mic { display: flex; align-items: center; gap: 8px; margin-top: 12px; padding: 0 var(--side); font-size: 1.45rem; line-height: 1.4; color: var(--text-2); }
  .mic :global(.icon) { flex: none; }
  .warn { background: var(--warn-soft); }
  .warn > :global(.icon) { color: var(--warn-text); }
  .warn b { font-weight: 600; }
  .parts { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(min-content, 1fr); margin: 16px var(--side) 13px; padding: 3px; border-radius: 12px; background: var(--surface-3); }
  .parts button { min-height: var(--touch); padding: 4px 2px !important; border-radius: 9.5px; text-align: center !important; font-size: min(1.5rem, calc(var(--w) * 0.072)) !important; font-weight: 500 !important; color: var(--text-2) !important; }
  .parts:has(> :nth-child(3)) button { font-size: min(1.5rem, calc(var(--w) * 0.053)) !important; }
  .parts [aria-selected='true'] { background: var(--surface) !important; color: var(--text) !important; font-weight: 600 !important; box-shadow: 0 1px 3px rgba(0, 0, 0, 0.13); }
  .parts button { position: relative; }
  /* An answer is there, and was not looked at. */
  .new { position: absolute; top: 7px; right: 8px; width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }
  .noted { margin-top: 13px; }
  .inp { display: block; resize: none; line-height: 1.4; max-height: 26vh; }
  /* Side by side, or one under the other when their words need the width. */
  .two { display: flex; flex-wrap: wrap; gap: 10px; margin: 12px var(--side) 0; }
  .two .bt { flex: 1 1 40%; }
  .lit { background: var(--accent-soft-2) !important; border-color: var(--accent) !important; color: var(--accent-text) !important; }
  .ends { display: grid; grid-template-columns: 1fr 1fr; gap: 11px; padding: 12px var(--side) calc(var(--safe-b) + 14px); border-top: 1px solid var(--line-strong); background: var(--bg); }
  :global(.xl) .ends { grid-template-columns: minmax(0, 1fr); }
  /* Under what is said: all on one line, the name of each below its drawing, and more room for the one that ends the meeting.
     Two lines of them where the words would not fit: a narrow phone, or a larger text. */
  .reading { container-type: inline-size; }
  .reading .ends { grid-template-columns: repeat(3, minmax(min-content, 1fr)) minmax(min-content, 1.3fr); gap: 8px; }
  .reading .ends .bt { padding: 6px; }
  .reading .ends .bt:not(.red) { flex-direction: column; gap: 2px; font-size: 1.3rem; }
  .reading .ends .bt > :global(.icon) { width: 20px; height: 20px; }
  /* Two lines fit in corners less round than Android's: words never touch the edge. */
  :global(.android) .reading .ends .bt { border-radius: 20px !important; }
  @container (width < 35rem) {
    .reading .ends { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  /* The head stays above all the notes. */
  .above, .cover:not(.split, .reading) .about { display: contents; }
  :is(.split, .reading) .about { display: grid; grid-template-columns: minmax(0, 1fr) auto; flex: none; align-items: end; }
  :is(.split, .reading) .about > * { grid-column: 1 / -1; }
  :is(.split, .reading) .about > h1 { grid-column: 1; align-self: center; }
  :is(.split, .reading) .about > .clock { grid-column: 2; padding: 0 var(--side); font-size: min(5.4rem, calc(var(--w) * 0.14)); }
  .reading .page { display: flex; flex-direction: column; padding: 0; }
  .reading .about > h1 { padding-right: 0; font-size: min(2.4rem, var(--one-word)); }
  .reading .about > .clock { align-self: center; font-size: min(3.4rem, calc(var(--w) * 0.14)); }
  :global(.xl) .reading .about > :is(h1, .clock) { grid-column: 1 / -1; padding-right: var(--side); }
  /* A few lines at least, where the page itself has to scroll: what the head, the tabs and the field leave, which are then whole. */
  .reading .page { container: reading / size; }
  .reading :is(.live, .asks) { flex: 1 0 clamp(3em, 100cqh - var(--safe-t) - var(--touch) - 84px - var(--foot), 11em); height: 0; border-top: 1px solid var(--line-strong); padding-top: 12px; }
  .right { display: contents; }
  .foot { flex: none; padding: 6px 0 10px; background: var(--bg); }
  .foot .cps { margin: 0 0 5px; }
  .foot .cp { min-height: 34px; padding: 3px 14px; font-size: 1.45rem; }
  .put { padding: 0 var(--side); }
  /* Where there is little room, it goes to the answers. */
  @container (height < 42rem) {
    .foot .less { display: none; }
  }
  .who { align-items: baseline; }
  .who > :last-child { min-width: 0; overflow-wrap: anywhere; }
  .split .page { display: grid; grid-template: auto minmax(0, 1fr) / 1.12fr 1fr; padding: 0; overflow: hidden; }
  .split .about { grid-column: 1 / -1; padding-bottom: 14px; border-bottom: 1px solid var(--line-strong); }
  .split .wv { --wave-h: 44px; margin-top: 8px; }
  .live, .asks, .split .mine { overflow: hidden auto; overscroll-behavior: contain; padding-bottom: 20px; outline: none; }
  /* The browser would hold the line in sight when the oldest sentences go, and no longer be at the end (`followEnd`). */
  .live, .asks { overflow-anchor: none; }
  .split .right { display: flex; flex-direction: column; container-type: size; min-width: 0; min-height: 0; border-left: 1px solid var(--line-strong); }
  .split :is(.mine, .asks) { flex: 1; min-height: 0; }
  .split .ends { grid-template-columns: repeat(4, minmax(0, 1fr)); padding-top: 11px; }
  :global(.xl) .split .ends { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  /* On a table: what is said above the fold, what is done below. */
  :global(.table) .cover { --w: 100vw; left: 0; padding-right: 0; }
  :global(.table) .split .page { display: flex; flex-direction: column; }
  :global(.table) .split .above { display: flex; flex: none; flex-direction: column; height: min(100%, var(--fold-top)); }
  :global(.table) .split .live { flex: 1; min-height: 0; }
  :global(.table) .split .right { flex: 1; margin-top: calc(var(--fold-bottom) - var(--fold-top)); padding-top: 8px; border-left: 0; }
  /* The keyboard has the lower half: the note being typed goes above the fold. */
  :global(.table.kb) .split .live { display: none; }
  :global(.table.kb) .split .above { height: auto; }
  :global(.table.kb) .split .page { flex: none; height: min(100%, var(--fold-top)); }
  :global(.table.kb) .split .right { margin-top: 0; }
  :global(.kb) .split .about > h1 { display: none; }
  :global(.kb) .cover:not(.split) .mine { margin-top: 12px; }
  .square { width: 13px; height: 13px; border-radius: 2px; background: currentColor; }
</style>
