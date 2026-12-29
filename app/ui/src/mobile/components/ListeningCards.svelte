<script lang="ts">
  // The meetings that the user's computers listen to, at the top of « Aujourd’hui »; then, on a line, those that are over or no longer
  // heard, and that are still to come.
  import { t } from '../../lib/i18n.svelte';
  import { thisMoment } from '../clock.svelte';
  import { awaited, listened, listening, whereLine, type There } from '../listening.svelte';
  import { meetingTitle } from '../meetingActions';
  import { newsOf } from '../questions.svelte';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';
  import Since from './Since.svelte';

  const later = $derived(awaited(thisMoment()));
  const open = (m: There) => (listening.open = m.meeting);
  const news = (m: There) => newsOf(m.here ?? m.meeting);
  const uid = $props.id();
</script>

{#each listened() as m, i (m.meeting)}
  {@const has = news(m)}
  <section class="listened" class:paused={m.state === 'paused'} aria-labelledby="{uid}-{i}">
    <p class="what">
      {#if m.state === 'paused'}<Ico name="pause" size={16} stroke={2.4} /><span>{t('En pause')}</span>{:else}<i></i><span>{t('Écoute')} · <Since from={m.started_at} /></span>{/if}
      {#if has}<span class="cp {has.failed ? 'warn' : 'acc'}">{has.text}</span>{/if}
    </p>
    <div class="which">
      <h2 id="{uid}-{i}">{meetingTitle(m)}</h2>
      <p><Ico name="laptop" size={18} stroke={1.6} /><span>{whereLine(m).text}</span></p>
    </div>
    <button type="button" class="bt pri" onclick={() => open(m)}><Ico name="ask" size={19} stroke={1.8} />{t('Demander')}</button>
  </section>
{/each}
{#if later.length}
  <div class="cd later">
    {#each later as m (m.meeting)}
      <Row icon="laptop" label={meetingTitle(m)} sub={news(m)?.text ?? (m.state === 'over' ? t('Terminée. Elle arrivera ici avec vos questions.') : whereLine(m).text)} more onclick={() => open(m)} />
    {/each}
  </div>
{/if}

<style>
  .listened { --tone: var(--live-text); --ground: var(--live); position: relative; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0 18px; margin: 14px var(--side) 0; padding: 13px 16px 16px; border: 1px solid color-mix(in srgb, var(--ground) 34%, var(--line)); border-radius: 20px; background: linear-gradient(172deg, color-mix(in srgb, var(--ground) 11%, var(--surface)), var(--surface) 88%); box-shadow: var(--shadow-xs); }
  .paused { --tone: var(--warn-text); --ground: var(--warn-text); }
  .what { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 11px; min-height: 26px; font-size: 1.3rem; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; font-variant-numeric: tabular-nums; color: var(--tone); }
  .what > i { flex: none; width: 11px; height: 11px; margin: 0 2px 0 4px; border-radius: 50%; background: var(--live-solid); box-shadow: 0 0 0 4px var(--live-soft); }
  .what .cp { flex: 0 1 auto; margin-left: auto; border-radius: 1.3rem; letter-spacing: 0; text-transform: none; white-space: normal; }
  .which { min-width: 0; }
  h2 { margin-top: 5px !important; font-size: 1.85rem; line-height: 1.3; font-weight: 600; overflow-wrap: anywhere; }
  .which p { display: flex; align-items: baseline; gap: 8px; margin-top: 3px; font-size: 1.5rem; line-height: 1.4; color: var(--text-2); }
  .which p > :global(.icon) { flex: none; align-self: center; }
  .which p > span { min-width: 0; overflow-wrap: anywhere; }
  .bt { margin-top: 13px !important; }
  /* A finger anywhere on it opens it. */
  .bt::after { content: ''; position: absolute; inset: 0; border-radius: inherit; }
  /* Room for its words and the button side by side. */
  :global(.two:not(.table)) .listened { grid-template-columns: minmax(0, 1fr) auto; align-items: center; }
  :global(.two:not(.table)) .listened > .what { grid-column: 1 / -1; }
  :global(.two:not(.table)) .listened > .bt { margin-top: 0 !important; min-width: 19rem; }
  .later { margin-top: 14px; }
</style>
