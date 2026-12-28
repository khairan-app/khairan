<script lang="ts">
  // The transcript, in a sheet above the summary: who spoke, chapters, and a search in its words.
  // Its speakers are named and its sentences corrected or removed there (#1447).
  import { onDestroy, onMount, tick } from 'svelte';
  import { onEvent } from '../../lib/api';
  import { initial, speakerColor, speakerName } from '../../lib/components/speakers';
  import { highlight } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { SegmentDeletes } from '../../lib/segmentDeletes.svelte';
  import type { Chapter, MeetingDetail, Segment, Speaker } from '../../lib/types';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import { moveOn, toField } from '../focus';
  import { line } from '../gestures';
  import { holdLine } from '../keepPlace';
  import { time, tn } from '../numbers';
  import Empty from './Empty.svelte';
  import Ico from './Ico.svelte';
  import Late from './Late.svelte';
  import SentenceSheet from './SentenceSheet.svelte';
  import Sheet from './Sheet.svelte';
  import SpeakerSheet from './SpeakerSheet.svelte';

  let {
    meeting,
    read,
    chapters: readChapters,
    speakers,
    voiceless = false,
    at = [],
    from = null,
    edit,
    lang,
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
    /** Or the one to open at without marking it. */
    from?: number | null;
    /** Absent for a meeting that is only read (the example). */
    edit?: {
      /** Listened to: its sentences are not corrected. */
      live: boolean;
      actions: MeetingDetail['actions'];
      /** A speaker was given a name. */
      onnamed: () => void;
    };
    /** The language the sentences are written in. */
    lang?: string;
    onclose: () => void;
  } = $props();

  let segments = $state.raw<Segment[] | null>(null);
  let chapters = $state.raw<Chapter[]>([]);
  let only = $state('');
  let searching = $state(false);
  let words = $state('');
  let box: HTMLElement | undefined = $state();

  /** A removed sentence is hidden at once, and deleted once « Annuler » is gone. */
  const deletes = new SegmentDeletes();
  onDestroy(() => deletes.flush());
  const said = $derived((segments ?? []).filter((s) => !s.is_echo && !s.private && !deletes.hidden.has(s.id)));
  /** « Moi » first, the others as they come into the talk. */
  const voices = $derived([...new Set(said.map((s) => s.speaker))].sort((a, b) => Number(b === 'Moi') - Number(a === 'Moi')));
  /** The voices of each person: two that were given the same name are one. */
  const people = $derived.by(() => {
    const all = new Map<string, string[]>();
    for (const l of voices) {
      const name = speakerName(l, speakers);
      all.set(name, [...(all.get(name) ?? []), l]);
    }
    return all;
  });
  const theirs = $derived(only && (people.get(speakerName(only, speakers)) ?? []));
  // Its last sentence removed, a speaker no longer filters: their chip is gone.
  $effect(() => {
    if (theirs && !theirs.length) only = '';
  });
  const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  /** Folded once: a search goes through hours of words at every key. */
  const folded = $derived(searching ? said.map((s) => fold(s.text)) : []);
  const wanted = $derived(fold(words.trim()));
  const shown = $derived(said.filter((s, i) => (!theirs || theirs.includes(s.speaker)) && (!wanted || !searching || folded[i].includes(wanted))));
  const titles = $derived(new Map(chapters.map((c) => [c.segment_id, c.title])));
  const marked = $derived(new Set(at));

  /** Those above it have their own height only once they are drawn: it would be pushed away. */
  let leave = () => {};
  onDestroy(() => leave());
  function show(id: number, block: 'center' | 'start' = 'center') {
    leave();
    const sentence = box?.querySelector(`[data-segment="${id}"]`);
    if (!sentence) return;
    const above = sentence.previousElementSibling;
    leave = holdLine(block === 'start' && above?.matches('.ch') ? above : sentence, block);
  }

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
    void load().then(tick).then(() => {
      const first = at[0] ?? from;
      if (first !== null) show(first);
    });
    return off;
  });

  async function toChapter() {
    const chosen = await selectDialog({ title: t('Chapitres'), label: t('Chapitres'), value: '', options: chapters.map((c) => ({ value: String(c.segment_id), label: `${time(c.ts)}  ${c.title}` })) });
    if (!chosen) return;
    only = words = '';
    searching = false;
    await tick();
    show(Number(chosen), 'start');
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

  let naming = $state<string | null>(null);
  let held = $state.raw<Segment | null>(null);

  /** The sentence under the finger: one long press for the whole list, hours of it have thousands. */
  let pressed: Element | null = null;
  const press = (e: Event) => (pressed = (e.target as Element).closest('.editable'));
  const hold = () => (held = said.find((s) => s.id === Number(pressed?.getAttribute('data-segment'))) ?? null);

  async function remove(id: number) {
    const index = shown.findIndex((s) => s.id === id);
    deletes.remove(id);
    await tick();
    // The button that had the focus went with its sentence: the next one's takes it.
    const left = box?.querySelectorAll<HTMLElement>('[data-more]');
    moveOn(left?.[Math.min(index, left.length - 1)]);
  }
</script>

<Sheet title={t('Transcription')} {onclose} tall closeButton>
  {#snippet left()}
    <button type="button" class="rb in tap" class:on={searching} aria-pressed={searching} aria-label={t('Rechercher dans la transcription')} onclick={() => { searching = !searching; words = ''; }}><Ico name="search" size={19} stroke={1.8} /></button>
  {/snippet}
  <div bind:this={box}>
    {#if searching}
      <div class="srch first" use:toField><Ico name="search" size={19} stroke={1.9} /><input type="search" bind:value={words} use:focus placeholder={t('Rechercher dans la transcription')} enterkeyhint="search" autocapitalize="off" autocomplete="off" /></div>
      {#if wanted}<p class="pp found" role="status">{tn(shown.length, '{n} phrase', '{n} phrases')}</p>{/if}
    {/if}
    {#if people.size > 1 || chapters.length}
      <div class="cps" class:first={!searching} role="group" aria-label={t('Intervenants et chapitres')}>
        {#each people as [name, [l]] (name)}
          {@const on = !!theirs && theirs.includes(l)}
          <button type="button" class="cp f tap who" class:on aria-pressed={on} onclick={() => (only = on ? '' : l)}><i class="av" style:--c={speakerColor(l)} aria-hidden="true">{initial(name)}</i>{name}</button>
        {/each}
        {#if chapters.length}<button type="button" class="cp f tap" onclick={() => void toChapter()}><Ico name="bullets" size={16} stroke={1.8} />{t('Chapitres')}</button>{/if}
      </div>
    {/if}
    {#if voiceless && voices.length < 2 && said.length}
      <div class="inf voices"><Ico name="users" size={19} /><p>{t('Les voix n’ont pas pu être distinguées dans cette réunion : tout est au même nom.')}</p></div>
    {/if}
    {#if segments === null}
      <Late />
    {:else if !said.length}
      <Empty icon="wave" title={t('Aucune phrase dans cette réunion.')} />
    {:else}
      <!-- A shorter way to the button of each sentence. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div use:line={edit ? { onHold: hold } : {}} ontouchstartcapture={press} oncontextmenucapture={press}>
      {#each shown as s (s.id)}
        {@const name = speakerName(s.speaker, speakers)}
        {@const colour = speakerColor(people.get(name)?.[0] ?? s.speaker)}
        {#if titles.has(s.id) && !(searching && wanted) && !only}<h3 class="ch">{titles.get(s.id)}</h3>{/if}
        {#if searching && wanted}
          <button type="button" class="said" style:--c={colour} data-segment={s.id} onclick={() => void open(s.id)}>
            <i class="av" aria-hidden="true">{initial(name)}</i><span><b>{name}</b> <time>{time(s.ts)}</time><span class="p" {lang}>{@html highlight(s.text, words)}</span></span>
          </button>
        {:else}
          {@const at = time(s.ts)}
          <!-- Held, or by its button: the same sheet. -->
          <div class="said" class:editable={!!edit} class:hit={marked.has(s.id)} style:--c={colour} data-segment={s.id}>
            <i class="av" aria-hidden="true">{initial(name)}</i>
            <div>
              {#if edit}<button type="button" class="name tap" data-speaker aria-label={t('Renommer {name}', { name })} onclick={() => (naming = s.speaker)}><b>{name}</b></button>{:else}<b>{name}</b>{/if}
              <time>{at}</time>
              {#if s.original_text !== null}<em>{t('Corrigée')}</em>{/if}
              <p {lang}>{s.text}</p>
            </div>
            {#if edit}<button type="button" class="more tap" data-more aria-label={t('Actions de la phrase de {time}', { time: at })} onclick={() => (held = s)}></button>{/if}
          </div>
        {/if}
      {/each}
      </div>
    {/if}
  </div>
</Sheet>

{#if edit && naming !== null}
  <SpeakerSheet {meeting} label={naming} {speakers} actions={edit.actions} onnamed={edit.onnamed} onclose={() => (naming = null)} />
{/if}
{#if edit && held}
  {@const sentence = held}
  <SentenceSheet
    {sentence}
    fixed={edit.live}
    onchange={(next) => (segments = (segments ?? []).map((x) => (x.id === next.id ? next : x)))}
    onremove={() => void remove(sentence.id)}
    onclose={() => (held = null)}
  />
{/if}

<style>
  .first { margin-top: 2px !important; }
  .on:global(.rb) { background: var(--accent-soft-2) !important; }
  .voices { margin: 2px 20px 8px !important; }
  .found { margin-top: 10px; font-size: 1.4rem; }
  .who { padding-left: 6px !important; gap: 7px !important; }
  .who .av { width: 24px; height: 24px; font-size: 12px; background-color: color-mix(in srgb, var(--k) 14%, var(--surface)); }
  .ch { margin: 15px 20px 3px !important; font-size: 1.7rem; line-height: 1.3; font-weight: 650; scroll-margin-top: 12px; }
  /* Hours of sentences: only those in view are laid out. */
  .said { display: grid !important; grid-template-columns: 31px minmax(0, 1fr); gap: 11px; width: 100%; padding: 8px 20px !important; content-visibility: auto; contain-intrinsic-size: auto 7.6rem; }
  .said .av { width: 31px; height: 31px; font-size: 13px; }
  .said b { font-size: 1.45rem; font-weight: 600; color: color-mix(in srgb, var(--c) 78%, var(--text)); }
  .said time { margin-left: 5px; font-size: 1.45rem; color: var(--text-3); }
  .editable { grid-template-columns: 31px minmax(0, 1fr) 24px; -webkit-touch-callout: none; }
  /* A row paints nothing outside itself (`content-visibility`): what a finger touches is moved down into it. */
  .name.tap::after, .more.tap::after { top: calc(50% + 7px); }
  .name b { overflow-wrap: anywhere; }
  .more { display: grid; place-items: center; align-self: start; width: 24px; height: 24px; color: var(--text-3); }
  /* Drawn by the style: an icon per sentence slows the opening of hours of them. */
  .more::before { content: '⋯'; font-size: 18px; line-height: 1; }
  .said em { margin-left: 6px; padding: 1px 7px; border-radius: 99px; background: var(--surface-3); font-style: normal; font-size: 1.25rem; color: var(--text-2); }
  .said p, .said .p { display: block; margin: 0; font-size: 1.65rem; line-height: 1.42; overflow-wrap: anywhere; }
  /* A sentence held opens its actions, « Copier » among them: the system does not select its words. */
  .said:not(.editable) p, .said .p { -webkit-user-select: text; user-select: text; }
  .hit { width: auto; margin: 4px 12px; padding: 9px 8px 11px !important; border-radius: 13px; background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
  .hit time { color: var(--text-2); }
</style>
