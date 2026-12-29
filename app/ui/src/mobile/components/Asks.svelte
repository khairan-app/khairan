<script lang="ts">
  // « Demander »: the questions put about a meeting that goes on, or is over on a computer only, and their answers, the last one at the
  // bottom, or what can be asked there.
  import { t } from '../../lib/i18n.svelte';
  import { followEnd } from '../followEnd';
  import { whoAnswers } from '../listening.svelte';
  import { isOpen, questionsOf } from '../questions.svelte';
  import { sync } from '../sync.svelte';
  import Ico from './Ico.svelte';
  import Question from './Question.svelte';

  let { meeting, goesOn = 'here', onsource }: { meeting: string; /** Recorded by this phone, listened to by a computer, or over. */ goesOn?: 'here' | 'there' | 'no'; onsource?: (at: number) => void } = $props();
  const all = $derived(questionsOf(meeting));
  const { computer, away } = $derived(whoAnswers(meeting));
  /** Nothing came back yet, and nothing can for now. */
  const waiting = $derived(away && all.every(isOpen));
</script>

{#snippet say(icon: string, title: string, text: string)}
  <div class="say"><i><Ico name={icon} size={27} stroke={1.6} /></i><b>{title}</b><p>{text}</p></div>
{/snippet}

<div class="asks" use:followEnd={{ whole: true, added: all.length }}>
  {#if !computer}
    {#if sync.computer}{@render say('laptop', t('Mettez à jour Khairan sur « {name} »', { name: sync.computer.name }), t('Sa version ne répond pas encore aux questions posées d’un autre appareil.'))}{/if}
  {:else if waiting}
    <div class="cd">{@render say('laptop', t('Les réponses viennent de votre ordinateur'), goesOn === 'here' ? t('L’enregistrement et la transcription continuent ici. Vos questions partiront dès qu’il revient.') : t('Vos questions partiront dès qu’il revient.'))}</div>
    {#if all.length}<h2 class="st up">{t('En attente')}</h2>{/if}
  {:else if !all.length}
    {@render say('ask', goesOn === 'no' ? t('Une question sur ce qui s’est dit ?') : t('Une question sur ce qui se dit ?'), t('{name} y répond avec ce qui a été dit, vos notes et vos réunions passées.', { name: computer.name }))}
  {/if}
  {#each all as q (q.id)}
    <div class="cd" class:busy={isOpen(q) && !away}><Question {q} {meeting} again={!!computer} {onsource} /></div>
  {/each}
</div>

<style>
  .asks { display: grid; grid-template-columns: minmax(0, 1fr); gap: 13px; padding: 2px 0 4px; }
  .asks > .cd { margin-top: 0; }
  .asks > .st { margin: 4px var(--side) -4px !important; }
  .busy { border-color: var(--accent-line); box-shadow: 0 0 0 3px var(--accent-soft); }
  .say { display: grid; justify-items: center; padding: 20px 26px 22px; text-align: center; overflow-wrap: anywhere; }
  .say i { display: grid; place-items: center; width: 56px; height: 56px; border-radius: 18px; background: var(--accent-soft); color: var(--accent-text); }
  .say b { margin-top: 13px; font-size: 1.7rem; line-height: 1.35; font-weight: 600; }
  @container (height < 42rem) {
    .say { padding-block: 12px; }
    .say i { display: none; }
    .say b { margin-top: 0; }
  }
  .say p { margin-top: 5px; font-size: 1.55rem; line-height: 1.45; color: var(--text-2); }
</style>
