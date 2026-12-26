<script lang="ts">
  // The transcript, in a sheet above the summary: who spoke, chapters, and a search in its words.
  import { onMount, tick } from 'svelte';
  import { onEvent } from '../../lib/api';
  import { initial, speakerColor, speakerName } from '../../lib/components/speakers';
  import { highlight } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import type { Chapter, Segment, Speaker } from '../../lib/types';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import { time, tn } from '../numbers';
  import Empty from './Empty.svelte';
  import Ico from './Ico.svelte';
  import Late from './Late.svelte';
  import Sheet from './Sheet.svelte';

  let {
    meeting,
    read,
    chapters: readChapters,
    speakers,
    voiceless = false,
    at = [],
    onclose,
  }: {
    /** Its id: what another device changes in it shows. */
    meeting: string;
    read: () => Promise<Segment[]>;
    chapters: () => Promise<Chapter[]>;
    speakers: Speaker[];
    /** Who says what could not be told. */
    voiceless?: boolean;
    /** The sentences to open at. */
    at?: number[];
    onclose: () => void;
  } = $props();

  let segments = $state.raw<Segment[] | null>(null);
  let chapters = $state.raw<Chapter[]>([]);
  let only = $state('');
  let searching = $state(false);
  let words = $state('');
  let box: HTMLElement | undefined = $state();

  const said = $derived((segments ?? []).filter((s) => !s.is_echo && !s.private));
  /** « Moi » first, the others as they come into the talk. */
  const labels = $derived([...new Set(said.map((s) => s.speaker))].sort((a, b) => Number(b === 'Moi') - Number(a === 'Moi')));
  const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  /** Folded once: a search goes through hours of words at every key. */
  const folded = $derived(searching ? said.map((s) => fold(s.text)) : []);
  const wanted = $derived(fold(words.trim()));
  const shown = $derived(said.filter((s, i) => (!only || s.speaker === only) && (!wanted || !searching || folded[i].includes(wanted))));
  const titles = $derived(new Map(chapters.map((c) => [c.segment_id, c.title])));
  const marked = $derived(new Set(at));

  const smooth = () => (matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth');
  const show = (id: number, behavior: ScrollBehavior = 'auto') => box?.querySelector(`[data-segment="${id}"]`)?.scrollIntoView({ block: 'center', behavior });

  let turn = 0;
  async function load() {
    const my = ++turn;
    try {
      const got = await read();
      if (my === turn) segments = got;
    } catch (e) {
      if (my !== turn) return;
      // What is on screen stays.
      segments ??= [];
      toastError(e);
    }
  }
  onMount(() => {
    const off = onEvent('steno://transcript', ({ meeting_id }) => void (meeting_id === meeting && load()));
    void readChapters().then((c) => (chapters = c ?? []), () => {});
    void load().then(tick).then(() => at.length && show(at[0]));
    return off;
  });

  async function toChapter() {
    const chosen = await selectDialog({ title: t('Chapitres'), label: t('Chapitres'), value: '', options: chapters.map((c) => ({ value: String(c.segment_id), label: `${time(c.ts)}  ${c.title}` })) });
    if (!chosen) return;
    only = words = '';
    searching = false;
    await tick();
    box?.querySelector(`[data-segment="${chosen}"]`)?.scrollIntoView({ block: 'start', behavior: smooth() });
  }
  /** From a sentence found to where it was said. */
  async function open(id: number) {
    searching = false;
    words = only = '';
    at = [id];
    await tick();
    show(id);
  }
  const focus = (el: HTMLInputElement) => el.focus();
</script>

<Sheet title={t('Transcription')} {onclose} tall closeButton>
  {#snippet left()}
    <button type="button" class="rb in tap" class:on={searching} aria-pressed={searching} aria-label={t('Rechercher dans la transcription')} onclick={() => { searching = !searching; words = ''; }}><Ico name="search" size={19} stroke={1.8} /></button>
  {/snippet}
  <div bind:this={box}>
    {#if searching}
      <label class="srch first"><Ico name="search" size={19} stroke={1.9} /><input type="search" bind:value={words} use:focus placeholder={t('Rechercher dans la transcription')} aria-label={t('Rechercher dans la transcription')} enterkeyhint="search" autocapitalize="off" autocomplete="off" /></label>
      {#if wanted}<p class="pp found" role="status">{tn(shown.length, '{n} phrase', '{n} phrases')}</p>{/if}
    {/if}
    {#if labels.length > 1 || chapters.length}
      <div class="cps" class:first={!searching} role="group" aria-label={t('Intervenants et chapitres')}>
        {#each labels as l (l)}
          {@const name = speakerName(l, speakers)}
          <button type="button" class="cp f tap who" class:on={only === l} aria-pressed={only === l} onclick={() => (only = only === l ? '' : l)}><i class="av" style:--c={speakerColor(l)} aria-hidden="true">{initial(name)}</i>{name}</button>
        {/each}
        {#if chapters.length}<button type="button" class="cp f tap" onclick={() => void toChapter()}><Ico name="bullets" size={16} stroke={1.8} />{t('Chapitres')}</button>{/if}
      </div>
    {/if}
    {#if voiceless && labels.length < 2 && said.length}
      <div class="inf voices"><Ico name="users" size={19} /><p>{t('Les voix n’ont pas pu être distinguées dans cette réunion : tout est au même nom.')}</p></div>
    {/if}
    {#if segments === null}
      <Late />
    {:else if !said.length}
      <Empty icon="wave" title={t('Aucune phrase dans cette réunion.')} />
    {:else}
      {#each shown as s (s.id)}
        {@const name = speakerName(s.speaker, speakers)}
        {#if titles.has(s.id) && !(searching && wanted) && !only}<h3 class="ch">{titles.get(s.id)}</h3>{/if}
        {#if searching && wanted}
          <button type="button" class="said" style:--c={speakerColor(s.speaker)} data-segment={s.id} onclick={() => void open(s.id)}>
            <i class="av" aria-hidden="true">{initial(name)}</i><span><b>{name}</b> <time>{time(s.ts)}</time><span class="p">{@html highlight(s.text, words)}</span></span>
          </button>
        {:else}
          <div class="said" class:hit={marked.has(s.id)} style:--c={speakerColor(s.speaker)} data-segment={s.id}>
            <i class="av" aria-hidden="true">{initial(name)}</i><div><b>{name}</b> <time>{time(s.ts)}</time><p>{s.text}</p></div>
          </div>
        {/if}
      {/each}
    {/if}
  </div>
</Sheet>

<style>
  .first { margin-top: 2px !important; }
  .on:global(.rb) { background: var(--accent-soft-2) !important; }
  .voices { margin: 2px 20px 8px !important; }
  .found { margin-top: 10px; font-size: 1.4rem; }
  .who { padding-left: 6px !important; gap: 7px !important; }
  .who .av { width: 24px; height: 24px; font-size: 12px; background-color: color-mix(in srgb, var(--k) 14%, var(--surface)); }
  .ch { margin: 15px 20px 3px !important; font-size: 1.7rem; line-height: 1.3; font-weight: 650; scroll-margin-top: 12px; }
  /* Hours of sentences: only those in view are laid out. */
  .said { display: grid !important; grid-template-columns: 31px minmax(0, 1fr); gap: 11px; width: 100%; padding: 8px 20px !important; content-visibility: auto; contain-intrinsic-size: auto 76px; }
  .said .av { width: 31px; height: 31px; font-size: 13px; }
  .said b { font-size: 1.45rem; font-weight: 600; color: color-mix(in srgb, var(--c) 78%, var(--text)); }
  .said time { margin-left: 5px; font-size: 1.45rem; color: var(--text-3); }
  .said p, .said .p { display: block; margin: 0; font-size: 1.65rem; line-height: 1.42; overflow-wrap: anywhere; -webkit-user-select: text; user-select: text; }
  .hit { width: auto; margin: 4px 12px; padding: 9px 8px 11px !important; border-radius: 13px; background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
  .hit time { color: var(--text-2); }
</style>
