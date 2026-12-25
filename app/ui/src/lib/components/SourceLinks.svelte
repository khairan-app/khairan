<script lang="ts">
  // Where a decision or an action comes from (#1099). On its meeting's page (`here`): ▶ plays the
  // passage when the audio is kept, and « Voir dans la transcription » opens the transcript panel at
  // its sentences, in a new history entry (Back closes it). Elsewhere (`link`): only the link to the
  // meeting's transcript, no ▶.
  import { canPlay, playFrom } from '../audioPlayer.svelte';
  import { t } from '../i18n.svelte';
  import { href } from '../router.svelte';
  import { goToTranscript } from '../openTranscript.svelte';
  import { sourceRoute } from '../sources';
  import type { ItemSource } from '../types';
  import Icon from './Icon.svelte';

  let { meetingId, source, label, mode }: { meetingId: string; source: ItemSource; label: string; mode: 'here' | 'link' } = $props();

  const playable = $derived(mode === 'here' && source.t0 != null && canPlay(meetingId, source.t0, false, source.segment_ids[0]));
  const showLabel = $derived(t('Voir dans la transcription : {text}', { text: label }));
</script>

<span class="src">
  {#if mode === 'here'}
    {#if playable}
      <button class="sl play" type="button" onclick={() => source.t0 != null && playFrom(source.t0)} title={t('Écouter le passage')} aria-label={t('Écouter le passage : {text}', { text: label })}><Icon name="play" size={10} /></button>
    {/if}
    <button class="sl" type="button" onclick={(e) => goToTranscript(sourceRoute(meetingId, source), e.currentTarget)} aria-label={showLabel}>{t('Voir dans la transcription')}</button>
  {:else}
    <a class="sl" href={href(sourceRoute(meetingId, source))} aria-label={showLabel}>{t('Voir dans la transcription')}</a>
  {/if}
</span>

<style>
  /* One line as long as it fits, a few pixels past its column at worst; a wider font wraps it
     rather than cut it (#1264). */
  .src { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 2px; flex: none; width: max-content; max-width: calc(100% + 8px); }
  .sl {
    all: unset;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 2px;
    border-radius: var(--r-pill);
    font-size: var(--fs-micro);
    color: var(--text-3);
    white-space: nowrap;
    cursor: pointer;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .sl:hover { background: var(--hover); color: var(--text-2); }
  .sl:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .sl.play { padding: 0; width: 20px; justify-content: center; }
</style>
