<script lang="ts">
  // « Demander », during the recording: the questions put and their answers, the last one at the bottom, or what can be asked there.
  import { t } from '../../lib/i18n.svelte';
  import { followEnd } from '../followEnd';
  import { isOpen, questionsOf } from '../questions.svelte';
  import { sync } from '../sync.svelte';
  import Ico from './Ico.svelte';
  import Question from './Question.svelte';

  let { meeting, onsource }: { meeting: string; onsource: (at: number) => void } = $props();
  const all = $derived(questionsOf(meeting));
  /** Nothing came back yet, and nothing can for now. */
  const waiting = $derived(sync.answererAway && all.every(isOpen));
</script>

{#snippet say(icon: string, title: string, text: string)}
  <div class="say"><i><Ico name={icon} size={27} stroke={1.6} /></i><b>{title}</b><p>{text}</p></div>
{/snippet}

<div class="asks" aria-live="polite" use:followEnd={{ whole: true, added: all.length }}>
  {#if !sync.answerer}
    {#if sync.computer}{@render say('laptop', t('Mettez à jour Khairan sur « {name} »', { name: sync.computer.name }), t('Sa version ne répond pas encore aux questions posées d’un autre appareil.'))}{/if}
  {:else if waiting}
    <div class="cd">{@render say('laptop', t('Les réponses viennent de votre ordinateur'), t('L’enregistrement et la transcription continuent ici. Vos questions partiront dès qu’il revient.'))}</div>
    {#if all.length}<h2 class="st up">{t('En attente')}</h2>{/if}
  {:else if !all.length}
    {@render say('ask', t('Une question sur ce qui se dit ?'), t('{name} y répond avec ce qui a été dit, vos notes et vos réunions passées.', { name: sync.answerer.name }))}
  {/if}
  {#each all as q (q.id)}
    <div class="cd" class:busy={isOpen(q) && !sync.answererAway}><Question {q} {meeting} again={!!sync.answerer} {onsource} /></div>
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
