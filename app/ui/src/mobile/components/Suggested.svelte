<script lang="ts">
  // What is worth asking once a meeting has gone on for a while, each in one touch.
  import { t } from '../../lib/i18n.svelte';
  import { ask, isOpen, questionsOf } from '../questions.svelte';

  let { meeting, seconds }: { meeting: string; /** Since the meeting began. */ seconds: number } = $props();
  const LONG_ENOUGH_S = 300;
  const all = $derived([
    { name: t('Résumer les 5 dernières minutes'), question: t('Résume les 5 dernières minutes.') },
    { name: t('Ce qui reste à trancher'), question: t('Qu’est-ce qui reste à trancher ?') },
    { name: t('Ce qui me concerne'), question: t('Qu’est-ce qui me concerne ? Ce qu’on m’a demandé, et ce que j’ai dit que je ferais.') },
  ]);
  const asked = $derived(questionsOf(meeting));
  const isAsked = (question: string) => asked.some((q) => q.query === question && isOpen(q));
</script>

{#if seconds >= LONG_ENOUGH_S}
  <div class="cps" class:less={asked.length > 0} role="group" aria-label={t('Questions proposées')}>
    {#each all as s (s.name)}<button type="button" class="cp acc tap" disabled={isAsked(s.question)} onclick={() => void ask(meeting, s.question)}>{s.name}</button>{/each}
  </div>
{/if}

<style>
  .cps { margin: 0 0 5px; }
  .cp { min-height: 34px; padding: 3px 14px; font-size: 1.45rem; }
  /* Where there is little room, it goes to the answers. */
  @container (height < 42rem) {
    .less { display: none; }
  }
</style>
