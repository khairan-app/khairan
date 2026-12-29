<script lang="ts">
  // A question put to the AI of the computer, then its answer, where it comes from, or why there is none.
  import Markdown from '../../lib/components/Markdown.svelte';
  import { sentence } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import type { Request } from '../../lib/types';
  import { unbreakable } from '../../lib/unbreakable';
  import { beginning, readAnswer, sourceWords } from '../answer';
  import { whoAnswers } from '../listening.svelte';
  import { time } from '../numbers';
  import { ask, cancel, isOpen } from '../questions.svelte';
  import Ico from './Ico.svelte';

  let { q, meeting, again, onsource }: { q: Request; meeting: string; /** It may be asked again. */ again: boolean; /** Goes where that was said, when the text is on this phone. */ onsource?: (at: number) => void } = $props();
  const answer = $derived(q.status === 'done' ? readAnswer(q.answer_md ?? q.summary ?? '') : null);
  const first = $derived(answer && beginning(answer.text));
  const away = $derived(whoAnswers(meeting).away);
  let whole = $state(false);
</script>

<article class="q" data-question={q.id} aria-live="polite" aria-busy={isOpen(q)}>
  <h3>{unbreakable(q.query)}</h3>
  {#if isOpen(q)}
    <button type="button" class="x tap" aria-label={t('Annuler la question')} onclick={() => void cancel(q)}><Ico name="x" size={18} stroke={2} /></button>
    {#if !away}<p class="busy"><i></i><span>{t('Khairan cherche dans vos réunions…')}</span></p>
    {:else if q.status === 'queued'}<p class="cp wait"><Ico name="clock" size={15} stroke={1.8} />{t('Posée à {time}, pas encore partie', { time: time(q.created_at) })}</p>
    {:else}<p class="dim">{t('Votre ordinateur a votre question. La réponse arrivera dès qu’il sera à portée.')}</p>{/if}
  {:else if answer && first}
    <div class="said"><Markdown source={whole ? answer.text : first.start} /></div>
    {#if first.more && !whole}<button type="button" class="on tap" onclick={() => (whole = true)}>{t('Lire la suite')}</button>{/if}
    {#if answer.sources.length}
      <div class="from">
        {#each answer.sources as s (`${s.at} ${s.name}`)}
          {#if onsource}<button type="button" class="cp tap" onclick={() => onsource(s.at)}><Ico name="clock" size={15} stroke={1.8} /><span>{sourceWords(s)}</span></button>
          {:else}<span class="cp"><Ico name="clock" size={15} stroke={1.8} /><span>{sourceWords(s)}</span></span>{/if}
        {/each}
      </div>
    {/if}
  {:else}
    <p class="dim">{sentence(q.error ?? t('Question restée sans réponse'))}</p>
    {#if again && q.status === 'error'}<button type="button" class="bt sm tap" onclick={() => void ask(meeting, q.query)}>{t('Réessayer')}</button>{/if}
  {/if}
</article>

<style>
  .q { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0 12px; padding: 13px 16px 14px; }
  .q > :global(*) { grid-column: 1 / -1; }
  h3 { font-size: 1.65rem; line-height: 1.35; font-weight: 600; overflow-wrap: anywhere; white-space: pre-line; }
  h3:has(+ .x) { grid-column: 1; }
  .q > .x { grid-column: 2; display: grid; place-items: center; align-self: start; width: 24px; height: 24px; color: var(--text-3); }
  .q > :global(:not(h3, .x)) { margin-top: 5px; }
  .dim, .busy { font-size: 1.55rem; line-height: 1.42; color: var(--text-2); overflow-wrap: anywhere; }
  .busy { display: flex; align-items: baseline; gap: 10px; }
  .busy i { flex: none; align-self: center; width: 16px; height: 16px; border: 2px solid var(--accent-line); border-top-color: var(--accent); border-radius: 50%; animation: turn 900ms linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
  .wait { justify-self: start; margin-top: 9px !important; padding: 3px 11px; border-radius: 15px; font-size: 1.4rem; white-space: normal; }
  .wait :global(.icon), .from :global(.icon) { flex: none; }
  .said :global(.md) { font-size: 1.6rem; line-height: 1.45; }
  .said :global(.md > :last-child) { margin-bottom: 0; }
  .said :global(:is(h1, h2, h3)) { display: block; margin: 10px 0 4px; font: 600 1.6rem / 1.4 var(--font); letter-spacing: 0; text-transform: none; color: var(--text); }
  .said :global(h2::before) { display: none; }
  .said :global(table) { display: block; overflow-x: auto; font-size: 1.45rem; }
  .q > .on { justify-self: start; min-height: 30px; font-size: 1.5rem; font-weight: 500; color: var(--accent-text); }
  /* Under each other, a finger still has the whole of each. */
  .from { display: flex; flex-wrap: wrap; gap: calc(var(--touch) - 32px) 8px; margin-top: 11px !important; }
  .from .cp { min-height: 32px; padding: 3px 12px; border: 1px solid var(--line-strong); font-size: 1.4rem; color: var(--text-2); }
  .bt { justify-self: start; margin-top: 10px !important; }
</style>
