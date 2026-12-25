<script lang="ts">
  // The text as it is written, the last sentence at the bottom. It follows while its end is on screen.
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Segment } from '../../lib/types';
  import { second } from '../numbers';
  import { rec } from '../recording.svelte';

  let { meeting: of }: { meeting: string } = $props();
  // Of one meeting: a sentence may still come while the page closes, when there is no meeting any more.
  const meeting = untrack(() => of);
  /** Hours of talk: the page of the meeting has it all. */
  const SHOWN = 120;
  let said = $state.raw<Segment[]>([]);
  let loaded = $state(false);
  let end: HTMLElement | undefined = $state();

  const wanted = (s: Segment) => s.meeting_id === meeting && !s.is_echo;
  async function add(s: Segment) {
    if (!wanted(s)) return;
    const page = end?.closest('[data-scroll]');
    const follows = !page || page.scrollHeight - page.scrollTop - page.clientHeight < 60;
    said = [...said.filter((x) => x.id !== s.id), s].slice(-SHOWN);
    await tick();
    if (follows) end?.scrollIntoView({ block: 'end' });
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

{#if said.length}
  <ol class="plain said" aria-live="off">
    {#each said as s (s.id)}
      <li class:aside={s.private}><time>{second(s.t0 ?? 0)}</time><p>{s.text}{#if s.private}<em>{t('Aparté')}</em>{/if}</p></li>
    {/each}
  </ol>
{:else if loaded}
  <p class="pp none">{rec.state?.sidecar === 'running' ? t('Le texte arrive quelques secondes après la parole.') : t('Le texte sera écrit dès que ce téléphone sera prêt. Le son, lui, est déjà gardé.')}</p>
{/if}
<div bind:this={end}></div>

<style>
  .said { display: grid; gap: 11px; padding: 2px var(--side) 0; }
  li { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 14px; align-items: baseline; }
  time { font-size: 1.35rem; color: var(--text-3); font-variant-numeric: tabular-nums; }
  p { font-size: 1.6rem; line-height: 1.45; overflow-wrap: anywhere; }
  .aside p { color: var(--text-3); }
  em { margin-left: 8px; font-style: normal; font-size: 1.3rem; color: var(--text-3); }
  .none { padding-top: 14px; text-align: center; }
</style>
