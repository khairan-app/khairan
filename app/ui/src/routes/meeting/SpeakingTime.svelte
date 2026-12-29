<script lang="ts">
  // Speaking time per speaker (issue #1031), from the sentences the transcript shows: computed
  // here, never stored nor sent anywhere (`lib/speakingTime.ts` says how it is counted).
  import type { Segment, Speaker } from '../../lib/types';
  import { speakingTime } from '../../lib/speakingTime';
  import { secondsDuration } from '../../lib/format';
  import { speakerColor, speakerName } from '../../lib/components/speakers';
  import { t } from '../../lib/i18n.svelte';

  // `pending`: the speakers are not told apart yet (meeting being listened to or just ended).
  let { segments, speakers, pending = false }: { segments: readonly Segment[]; speakers: Speaker[]; pending?: boolean } = $props();

  const stats = $derived(speakingTime(segments));
  const together = $derived(pending && stats.speakers.some((s) => s.label === 'Eux'));
</script>

{#if stats.total > 0}
  <section class="talk" aria-labelledby="talk-title">
    <h3 id="talk-title" class="label">{t('Temps de parole')} <span class="faint tnum">{secondsDuration(Math.round(stats.total))}</span></h3>
    <div class="bar" aria-hidden="true">
      {#each stats.speakers as s (s.label)}
        <span style="--c: {speakerColor(s.label)}; flex-grow: {s.share}"></span>
      {/each}
    </div>
    <ul class="rows" aria-labelledby="talk-title">
      {#each stats.speakers as s (s.label)}
        <li style="--c: {speakerColor(s.label)}">
          <span class="dot" aria-hidden="true"></span>
          <span class="name">{speakerName(s.label, speakers)}</span>
          <span class="pct tnum">{t('{p} %', { p: s.percent })}</span>
          <span class="faint tnum">{secondsDuration(Math.round(s.seconds))}</span>
        </li>
      {/each}
    </ul>
    <p class="faint small">
      {#if together}{t('« Eux » regroupe les autres participants jusqu’à ce que les intervenants soient distingués, à la fin de la réunion.')}{' '}{/if}
      {t('Calculé sur l’ordinateur à partir des heures des phrases, sans les apartés ; les silences ne comptent pas.')}
    </p>
  </section>
{/if}

<style>
  .talk { margin: 6px 0 14px; display: flex; flex-direction: column; gap: 8px; }
  .talk p { margin: 0; }
  .talk h3 .tnum { text-transform: none; }
  .bar { display: flex; gap: 2px; height: 8px; border-radius: var(--r-pill); overflow: hidden; background: var(--surface-2); }
  .bar span { flex-basis: 0; min-width: 2px; background: var(--c); }
  .rows { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 4px 16px; font-size: var(--fs-meta); }
  .rows li { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--c); flex: none; }
  /* A contrast theme of Windows would take the colours of the voices away. */
  .bar, .dot { forced-color-adjust: none; }
  .name { font-weight: 600; color: color-mix(in srgb, var(--c) 80%, var(--text)); overflow-wrap: anywhere; }
  .pct { color: var(--text); }
</style>
