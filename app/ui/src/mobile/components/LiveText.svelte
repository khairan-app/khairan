<script lang="ts">
  // The text as it is written, the last sentence at the bottom. It follows while its end is on screen.
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Segment } from '../../lib/types';
  import { second } from '../numbers';
  import { rec } from '../recording.svelte';
  import { speech } from '../speech.svelte';

  let { meeting: of }: { meeting: string } = $props();
  // Of one meeting: a sentence may still come while the page closes, when there is no meeting any more.
  const meeting = untrack(() => of);
  /** Hours of talk: the page of the meeting has it all. */
  const SHOWN = 120;
  let said = $state.raw<Segment[]>([]);
  let loaded = $state(false);
  let end: HTMLElement | undefined = $state();
  /** In a part of its own, beside the notes: it stays at its end, whatever the screen becomes, until the user goes up in it. */
  let atEnd = true;
  const own = () => end?.closest<HTMLElement>('.live[data-scroll]') ?? null;
  const toEnd = (part: HTMLElement) => part.scrollTo({ top: part.scrollHeight });

  const wanted = (s: Segment) => s.meeting_id === meeting && !s.is_echo;
  async function add(s: Segment) {
    if (!wanted(s)) return;
    const part = own();
    const page = end?.closest('[data-scroll]');
    const follows = part ? atEnd : !page || page.scrollHeight - page.scrollTop - page.clientHeight < 60;
    said = [...said.filter((x) => x.id !== s.id), s].slice(-SHOWN);
    await tick();
    if (!follows) return;
    if (part) toEnd(part);
    else end?.scrollIntoView({ block: 'end' });
  }
  /** Its size changes with the phone, and with it where its end is: only what the user does in it counts. */
  function follow(node: HTMLElement) {
    let size = '';
    const sizes = () => {
      const part = own();
      return part ? `${part.clientWidth} ${part.clientHeight} ${part.scrollHeight}` : '';
    };
    const seen = new ResizeObserver(() => {
      size = sizes();
      const part = own();
      if (part && atEnd) toEnd(part);
    });
    const scrolled = (e: Event) => {
      const part = own();
      if (part && e.target === part && size === sizes() && part.scrollHeight - part.clientHeight > 60) atEnd = part.scrollHeight - part.scrollTop - part.clientHeight < 60;
    };
    document.addEventListener('scroll', scrolled, { capture: true, passive: true });
    if (node.parentElement) seen.observe(node.parentElement);
    seen.observe(node);
    return {
      destroy() {
        seen.disconnect();
        document.removeEventListener('scroll', scrolled, { capture: true });
      },
    };
  }
  onMount(() => {
    const offs = [onEvent('steno://segment', (s) => void add(s))];
    void api.getTranscript(meeting, true).then((all) => {
      const read = all.filter(wanted);
      const later = said.filter((s) => !read.some((r) => r.id === s.id));
      said = [...read, ...later].slice(-SHOWN);
      loaded = true;
    }, () => (loaded = true));
    return () => offs.forEach((off) => off());
  });
</script>

<div class="text" use:follow>
  {#if said.length}
    <ol class="plain said" aria-live="off">
      {#each said as s (s.id)}
        <li class:aside={s.private}><time>{second(s.t0 ?? 0)}</time><p>{s.text}{#if s.private}<em>{t('Aparté')}</em>{/if}</p></li>
      {/each}
    </ol>
  {:else if loaded}
    <p class="pp none">{rec.state?.sidecar === 'running' && !speech.missing ? t('Le texte arrive quelques secondes après la parole.') : t('Le texte sera écrit dès que ce téléphone sera prêt. Le son, lui, est déjà gardé.')}</p>
  {/if}
  <div bind:this={end}></div>
</div>

<style>
  .said { display: grid; gap: 11px; padding: 2px var(--side) 0; }
  li { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 14px; align-items: baseline; }
  time { font-size: 1.35rem; color: var(--text-3); font-variant-numeric: tabular-nums; }
  p { font-size: 1.6rem; line-height: 1.45; overflow-wrap: anywhere; }
  .aside p { color: var(--text-3); }
  em { margin-left: 8px; font-style: normal; font-size: 1.3rem; color: var(--text-3); }
  .none { padding-top: 14px; text-align: center; }
</style>
