<script lang="ts">
  // The meeting's transcript, in a panel beside the document (over it when the page is narrow).
  // Mounted only while open; its state (`tab=transcript`, `segment`, `sources`) is in the address.
  import { onMount, tick } from 'svelte';
  import type { MeetingDetail, RecordedHere } from '../../lib/types';
  import Icon from '../../lib/components/Icon.svelte';
  import { clockTime, player, togglePlayback } from '../../lib/audioPlayer.svelte';
  import { t } from '../../lib/i18n.svelte';
  import TranscriptTab from './TranscriptTab.svelte';

  let {
    detail,
    awaited = null,
    focusId,
    sourceIds,
    at,
    expanded = $bindable(false),
    focusHeading = false,
    covers = false,
    onclose,
    reload,
  }: {
    detail: MeetingDetail;
    /** Its text is still to be written from its recording. */
    awaited?: RecordedHere | null;
    focusId?: string;
    sourceIds?: string;
    /** A note's time (`?at=`): the transcript opens at the sentence said then. */
    at?: string;
    /** The panel takes the whole page pane, the document is hidden. */
    expanded?: boolean;
    /** Opened by the toggle: the focus goes to the panel's heading. */
    focusHeading?: boolean;
    /** The document is under the panel, out of reach. */
    covers?: boolean;
    onclose: () => void;
    reload: () => Promise<void>;
  } = $props();

  // The meeting's kept audio: its player is in the document's header, which the panel may cover.
  const kept = $derived(player.audio?.meeting_id === detail.meeting.id && player.audio.state === 'kept');
  let heading: HTMLHeadingElement | undefined = $state();
  onMount(() => {
    if (focusHeading) heading?.focus({ preventScroll: true });
  });

  // Expanding or shrinking keeps the place being read: the sentence at the top of the panel stays
  // there, although the text reflows to the new width. The panel only scrolls to a source when it
  // is opened at it (`TranscriptTab`). Put back once the DOM has changed, then over the next two
  // frames, in case the engine moves the view after its own layout (WebKit was seen scrolling back
  // to the focused source sentence).
  let body: HTMLDivElement | undefined = $state();
  type Anchor = { el: HTMLElement | null; offset: number; scrollTop: number };
  function readAnchor(): Anchor | null {
    if (!body) return null;
    const top = body.getBoundingClientRect().top;
    const el = [...body.querySelectorAll<HTMLElement>('[data-segment]')].find((s) => s.getBoundingClientRect().bottom > top + 1) ?? null;
    return { el, offset: el ? el.getBoundingClientRect().top - top : 0, scrollTop: body.scrollTop };
  }
  function restore(a: Anchor) {
    if (!body) return;
    // At the very top (speakers, table of contents), it stays at the top.
    if (a.scrollTop === 0 || !a.el?.isConnected) {
      body.scrollTop = a.scrollTop;
      return;
    }
    body.scrollTop += a.el.getBoundingClientRect().top - body.getBoundingClientRect().top - a.offset;
  }
  async function toggleExpanded() {
    const anchor = readAnchor();
    expanded = !expanded;
    if (!anchor) return;
    await tick();
    restore(anchor);
    requestAnimationFrame(() => {
      restore(anchor);
      requestAnimationFrame(() => restore(anchor));
    });
  }

  /** A field Escape belongs to (a switch or a checkbox is not one). */
  function editable(el: EventTarget | null): boolean {
    if (!(el instanceof HTMLElement)) return false;
    if (el instanceof HTMLInputElement) return !['checkbox', 'radio', 'button', 'submit', 'reset'].includes(el.type);
    return el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable;
  }

  // Escape closes the panel, unless something inside already used it (a sentence being edited, a
  // menu, the passage being chosen) or the focus is in a field.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || editable(e.target) || editable(document.activeElement)) return;
    e.preventDefault();
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes the panel from anywhere inside it) -->
<aside id="transcript-panel" class="tpanel" class:expanded aria-labelledby="transcript-panel-title" {onkeydown}>
  <div class="phead row">
    <h2 id="transcript-panel-title" class="grow" tabindex="-1" bind:this={heading}>{t('Transcription')}</h2>
    {#if kept}
      <span class="tnum small muted ptime">{clockTime(player.current)}</span>
      <button
        class="btn ghost icon sm"
        onclick={togglePlayback}
        disabled={!player.ready}
        aria-label={player.playing ? t('Pause') : t('Lecture')}
        title={player.playing ? t('Pause') : t('Lecture')}
      ><Icon name={player.playing ? 'pause' : 'play'} size={14} /></button>
    {/if}
    <button
      class="btn ghost icon sm"
      aria-pressed={expanded}
      aria-label={expanded ? t('Réduire la transcription') : t('Agrandir la transcription')}
      title={expanded ? t('Réduire la transcription') : t('Agrandir la transcription')}
      onclick={toggleExpanded}
    ><Icon name={expanded ? 'shrink' : 'expand'} size={15} /></button>
    <button class="btn ghost icon sm" aria-label={t('Fermer la transcription')} title={t('Fermer la transcription')} onclick={onclose}><Icon name="x" size={15} /></button>
  </div>
  <div class="pbody scroll" bind:this={body}>
    <TranscriptTab {detail} {awaited} alone={covers} {focusId} {sourceIds} {at} {reload} />
  </div>
</aside>

<style>
  /* Narrow page pane (and expanded): over the document, the whole pane. */
  .tpanel {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
    animation: appear var(--t) var(--ease);
  }
  /* Wide enough: beside the document. */
  @container meeting (min-width: 760px) {
    .tpanel:not(.expanded) { position: relative; inset: auto; z-index: auto; flex: none; width: clamp(300px, 40%, 480px); border-left: 1px solid var(--line); }
  }
  .phead { flex: none; gap: 2px; align-items: center; padding: 14px 12px 10px 20px; border-bottom: 1px solid var(--line); }
  .ptime { margin-right: 2px; }
  .phead h2 { font-size: var(--fs-h3); font-weight: 600; margin: 0; }
  .phead h2:focus { outline: none; }
  .phead h2:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 4px; }
  .pbody { flex: 1; min-height: 0; }
  /* The transcript is narrower here than in a whole page: less room on the sides. */
  .pbody > :global(.wrap) { padding: 0 20px 40px; max-width: 920px; }
  .tpanel.expanded .pbody > :global(.wrap) { padding: 0 32px 48px; }
</style>
