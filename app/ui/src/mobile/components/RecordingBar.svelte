<script lang="ts">
  // « A recording goes on », above the tabs, wherever the user is in the app.
  import { t } from '../../lib/i18n.svelte';
  import { meetingTitle } from '../meetingActions';
  import { second, secondInWords } from '../numbers';
  import { goOnRecording, markMoment, pauseRecording, rec } from '../recording.svelte';
  import Ico from './Ico.svelte';
  const m = $derived(rec.meeting);
</script>

{#if m}
  <section class="on-air glass thick" class:paused={rec.paused} aria-label={t('Enregistrement')}>
    <button type="button" class="to" onclick={() => (rec.open = true)}>
      <i></i>
      <span><b>{meetingTitle(m)}</b><small>{rec.closing ? t('Fin de l’enregistrement…') : rec.paused ? t('En pause') : t('Enregistrement')} · <span aria-hidden="true">{second(rec.seconds)}</span><span class="sr-only">{secondInWords(rec.seconds)}</span></small></span>
    </button>
    <button type="button" class="rd tap" aria-label={t('Marquer ce moment')} disabled={rec.asking} onclick={() => void markMoment()}><Ico name="flag" size={19} stroke={1.8} /></button>
    {#if rec.paused}
      <button type="button" class="rd tap" aria-label={t('Reprendre l’enregistrement')} disabled={rec.asking} onclick={() => void goOnRecording()}><Ico name="mic" size={20} stroke={1.9} /></button>
    {:else}
      <button type="button" class="rd tap" aria-label={t('Mettre en pause')} disabled={rec.asking || rec.closing} onclick={() => void pauseRecording()}><Ico name="pause" size={20} stroke={2} /></button>
    {/if}
  </section>
{/if}

<style>
  /* « Enregistrement » keeps to one line, whatever the size of the text: the buttons are next to it. */
  .on-air { --tone: var(--live-text); position: absolute; left: 12px; right: 12px; bottom: calc(var(--tabs-h) + var(--safe-b) + 11px); z-index: 28; display: flex; align-items: center; gap: 10px; min-height: 58px; padding-right: 11px; border-radius: 18px; background: var(--surface); border: 1px solid color-mix(in srgb, var(--live) 30%, var(--line)); box-shadow: 0 6px 22px rgba(20, 30, 26, 0.13); }
  :global(.ios) .on-air { left: var(--tabs-x); right: var(--tabs-x); border-radius: 29px; }
  :global(.ios) .on-air .rd { background: none !important; }
  /* Under its list, or under the page alone. */
  :global(.side) .on-air { --w: min(560px, var(--room)); left: calc(var(--rail-l) + 12px); right: calc(var(--rail-r) + 12px); max-width: 560px; margin: 0 auto; }
  :global(.two:not(.table)) .on-air { --w: var(--list-w); right: auto; width: calc(var(--list-w) - 24px); }
  .on-air.paused { --tone: var(--warn-text); border-color: color-mix(in srgb, var(--warn-text) 30%, var(--line)); }
  .to { flex: 1; display: flex !important; align-items: center; gap: 11px; min-width: 0; min-height: 56px; padding: 7px 0 7px 18px !important; }
  .to i { flex: none; width: 11px; height: 11px; border-radius: 50%; background: var(--live-solid); box-shadow: 0 0 0 4px var(--live-soft); }
  .paused .to i { background: var(--warn-text); box-shadow: 0 0 0 4px var(--warn-soft); }
  .to span { min-width: 0; }
  b { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 1; line-clamp: 1; overflow-wrap: anywhere; font-size: min(1.6rem, calc((var(--w) - 183px) * 0.19)); line-height: 1.3; font-weight: 600; }
  :global(.xl) b { -webkit-line-clamp: 2; line-clamp: 2; }
  small { display: block; font-size: min(1.4rem, calc((var(--w) - 183px) * 0.152)); line-height: 1.35; font-variant-numeric: tabular-nums; color: var(--tone); }
  .rd { display: grid !important; flex: none; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--surface-3) !important; color: var(--accent-text) !important; }
</style>
