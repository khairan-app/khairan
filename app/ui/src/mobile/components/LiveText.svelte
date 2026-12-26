<script lang="ts">
  // The text as it is written, the last sentence at the bottom, in the part of the page that scrolls around it.
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Segment } from '../../lib/types';
  import { second } from '../numbers';
  import { rec } from '../recording.svelte';
  import { speech } from '../speech.svelte';
  import { meetingLang } from '../textLanguage.svelte';

  let { meeting: of, project }: { meeting: string; project?: number | null } = $props();
  // Of one meeting: a sentence may still come while the page closes, when there is no meeting any more.
  const meeting = untrack(() => of);
  /** Hours of talk: the page of the meeting has it all. */
  const SHOWN = 120;
  let said = $state.raw<Segment[]>([]);
  let loaded = $state(false);
  // Read once: a language changed during the meeting is that of the text only at its end.
  let lang = $state<string>();
  /** Not while the user reads an earlier sentence. */
  let atEnd = true;

  const wanted = (s: Segment) => s.meeting_id === meeting && !s.is_echo;
  function add(s: Segment) {
    if (!wanted(s)) return;
    const all = [...said.filter((x) => x.id !== s.id), s];
    // Without its first sentences, what is being read would move.
    said = atEnd ? all.slice(-SHOWN) : all;
  }
  /** The part stays at its end, whatever comes and whatever the screen becomes, until the user goes up in it. */
  function follow(node: HTMLElement) {
    const part = node.closest<HTMLElement>('[data-scroll]')!;
    const sizes = () => `${part.clientWidth} ${part.clientHeight} ${part.scrollHeight}`;
    let size = '';
    const seen = new ResizeObserver(() => {
      size = sizes();
      if (atEnd) part.scrollTo({ top: part.scrollHeight });
    });
    // Another size moves it too: only what the user does in it counts.
    const scrolled = () => {
      if (size === sizes() && part.scrollHeight - part.clientHeight > 60) atEnd = part.scrollHeight - part.scrollTop - part.clientHeight < 60;
    };
    part.addEventListener('scroll', scrolled, { passive: true });
    seen.observe(part);
    seen.observe(node);
    return {
      destroy() {
        seen.disconnect();
        part.removeEventListener('scroll', scrolled);
      },
    };
  }
  onMount(() => {
    const offs = [onEvent('steno://segment', add)];
    void meetingLang(meeting, project).then((code) => (lang = code));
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
        <li class:aside={s.private}><time>{second(s.t0 ?? 0)}</time><p><span {lang}>{s.text}</span>{#if s.private}<em>{t('Aparté')}</em>{/if}</p></li>
      {/each}
    </ol>
  {:else if loaded}
    <p class="pp none">{rec.state?.sidecar === 'running' && !speech.missing ? t('Le texte arrive quelques secondes après la parole.') : t('Le texte sera écrit dès que ce téléphone sera prêt. Le son, lui, est déjà gardé.')}</p>
  {/if}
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
