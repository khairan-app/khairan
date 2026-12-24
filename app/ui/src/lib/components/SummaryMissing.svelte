<script lang="ts">
  // The home screen's recent meetings left without a summary (#1292): each opens its meeting, where
  // the summary can be asked for. « Masquer » hides the ones shown, for good, on this computer.
  import { href } from '../router.svelte';
  import { capabilities } from '../capabilities.svelte';
  import { missingSummaryAgent } from '../summaryAgent';
  import { hiddenSummaries, hideSummaries } from '../summaryMissing';
  import { relDay } from '../format';
  import { t } from '../i18n.svelte';
  import type { MeetingSummary } from '../types';

  const SHOWN = 3;

  let { meetings, onhidden }: { meetings: MeetingSummary[]; onhidden: () => void } = $props();

  let hidden = $state.raw(hiddenSummaries());
  // The core marks them; a confidential one only the local AI can write (D-001).
  const left = $derived(
    meetings.filter((m) => m.summary_missing && m.segment_count > 0 && !hidden.has(m.id) && (!m.confidential || capabilities.confidential_summary)),
  );

  // Whether an installed agent could write them, asked once, and only when there is one to show.
  let agent = $state(false);
  let asked = false;
  $effect(() => {
    if (asked || !left.length) return;
    asked = true;
    missingSummaryAgent({ project_id: null, confidential: false })
      .then((missing) => (agent = !missing || missing.others.length > 0))
      .catch(() => {});
  });
  const shown = $derived(agent || capabilities.local_ready ? left.slice(0, SHOWN) : []);

  function hide() {
    hidden = hideSummaries(shown.map((m) => m.id));
    onhidden();
  }
</script>

{#if shown.length}
  <section aria-labelledby="nosum-h">
    <div class="sec">
      <h2 id="nosum-h">{t('Sans compte rendu')}</h2>
      <button class="btn ghost sm" onclick={hide} title={t('Ne plus montrer ces réunions ici')}>{t('Masquer')}</button>
    </div>
    <ul>
      {#each shown as m (m.id)}
        <li>
          <a href={href(`/meetings/${m.id}`)}>
            <span class="ti grow ellipsis">{m.title ?? t('Réunion sans titre')}</span>
            <span class="small faint tnum">{relDay(m.started_at)}</span>
          </a>
        </li>
      {/each}
    </ul>
    {#if left.length > shown.length}<p class="more"><a href={href('/meetings')}>{t('Voir toutes les réunions')}</a></p>{/if}
  </section>
{/if}

<style>
  .sec { display: flex; justify-content: space-between; align-items: center; margin: 18px 0 6px; }
  h2 { margin: 0; font-size: 12px; font-weight: 650; color: var(--text-2); }
  ul { list-style: none; margin: 0; padding: 4px 12px; background: var(--surface); border-radius: 10px; box-shadow: inset 0 0 0 1px var(--line); }
  li { border-bottom: 1px solid var(--line); }
  li:last-child { border-bottom: 0; }
  li a { display: flex; gap: 10px; align-items: baseline; min-height: 24px; padding: 7px 0; color: inherit; text-decoration: none; }
  li a:hover .ti { text-decoration: underline; }
  .ti { min-width: 0; font-weight: 600; font-size: 13px; }
  .more { margin: 4px 0 0; font-size: 12px; text-align: right; }
  .more a { display: inline-block; min-height: 24px; line-height: 24px; font-weight: 500; color: var(--accent-text); text-decoration: none; }
  .more a:hover { text-decoration: underline; }
</style>
