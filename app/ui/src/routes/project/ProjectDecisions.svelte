<script lang="ts">
  // The project's decisions: those that stand, then those a later meeting replaced.
  import { api } from '../../lib/api';
  import { href } from '../../lib/router.svelte';
  import type { Decision, MeetingSummary } from '../../lib/types';
  import { dayLabel } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import type { Corrections } from '../../lib/corrections.svelte';
  import EditButton from '../../lib/components/EditButton.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import ItemEditor from '../../lib/components/ItemEditor.svelte';
  import SourceLinks from '../../lib/components/SourceLinks.svelte';
  import { hasSource } from '../../lib/sources';

  let { decisions, meetings, corrections }: { decisions: Decision[]; meetings: MeetingSummary[]; corrections: Corrections } = $props();

  // Standing decisions first; those a later meeting replaced after them.
  const sortedDecisions = $derived([...decisions.filter((d) => !d.replaced_in), ...decisions.filter((d) => d.replaced_in)]);
  async function restoreDecision(d: Decision) {
    try {
      await api.restoreDecision(d.id);
      d.replaced_in = null;
      d.replaced_by = null;
    } catch (e) {
      toastError(e);
    }
  }
</script>

{#if decisions.length}
  <ul class="list">
    {#each sortedDecisions as d (d.id)}
      <li class:replaced={!!d.replaced_in}>
        {#if corrections.editing === `decision-${d.id}`}
          <ItemEditor kind="decision" text={d.text} onsave={(change) => corrections.saveDecision(d.id, change)} oncancel={() => corrections.close()} />
        {:else}
        <span class="bullet" aria-hidden="true"><Icon name={d.replaced_in ? 'swap' : 'check'} size={11} stroke={2.2} /></span>
        <div class="grow">
          <p class="txt">{d.text}</p>
          <p class="sub small"><a href={href(`/meetings/${d.meeting_id}`)}><Icon name="meetings" size={12} />{meetings.find((m) => m.id === d.meeting_id)?.title ?? t('Réunion')}</a><span class="sep">·</span>{dayLabel(d.created_at)}</p>
          {#if hasSource(d.source)}<p class="src-row"><SourceLinks mode="link" meetingId={d.meeting_id} source={d.source} label={d.text} /></p>{/if}
          {#if d.replaced_in}
            <p class="repl small">
              <span>{t('Remplacée par : {text}', { text: d.replaced_by ?? '' })}</span>
              <a href={href(`/meetings/${d.replaced_in}`)}>{meetings.find((m) => m.id === d.replaced_in)?.title ?? t('Réunion')}</a>
              <button class="btn ghost sm" onclick={() => restoreDecision(d)} aria-label={t('« {text} » est toujours valable', { text: d.text })}>{t('Toujours valable')}</button>
            </p>
          {/if}
        </div>
        <EditButton key="decision-{d.id}" text={d.text} onclick={() => corrections.open(`decision-${d.id}`)} />
        {/if}
      </li>
    {/each}
  </ul>
{:else}
  <div class="empty"><Icon name="actions" size={24} stroke={1.5} /><p>{t('Aucune décision pour l’instant.')}</p></div>
{/if}

<style>
  .sub { color: var(--text-3); font-size: var(--fs-meta); margin-top: 2px; display: flex; align-items: center; flex-wrap: wrap; }
  .sub a { color: var(--text-2); text-decoration: none; display: inline-flex; align-items: center; gap: 5px; }
  .sep { margin: 0 6px; }
  .src-row { margin: 3px 0 0 -6px; }
  .list { list-style: none; margin: 0; padding: 4px 0; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); overflow: hidden; }
  .list li { display: flex; align-items: flex-start; gap: 14px; padding: 12px 16px; border-top: 1px solid var(--line); }
  .list li:first-child { border-top: 0; }
  /* In a narrow panel the owner, date and pencil go under the text, together (#1290). */
  .list li { flex-wrap: wrap; }
  .list li > .grow { flex: 1 1 130px; min-width: 0; }
  .txt { font-size: var(--fs-body); line-height: 1.45; }
  .bullet { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; background: var(--ok-soft); color: var(--ok); flex: none; margin-top: 1px; }
  li.replaced .txt { color: var(--text-3); text-decoration: line-through; }
  li.replaced .bullet { background: var(--surface-2); color: var(--text-3); }
  .repl { margin-top: 6px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; color: var(--text-2); }
  .repl a { color: var(--text-2); }
</style>
