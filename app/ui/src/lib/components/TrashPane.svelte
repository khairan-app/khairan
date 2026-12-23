<script lang="ts">
  // The frame of a trash, the notes' and the meetings': header, « Vider la corbeille », the rows.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import { t } from '../i18n.svelte';

  let {
    subtitle,
    total,
    loading,
    emptying,
    onempty,
    children,
    ...rest
  }: { subtitle: string; total: number; loading: boolean; emptying: boolean; onempty: () => void; children: Snippet } & HTMLAttributes<HTMLElement> = $props();
</script>

<section class="trash-pane" aria-label={t('Corbeille')} {...rest}>
  <header class="thead">
    <div class="row top">
      <div class="said">
        <h1>{t('Corbeille')}</h1>
        <p class="sub">{subtitle}</p>
      </div>
      {#if total > 0}
        <button type="button" class="btn danger sm" disabled={emptying} onclick={onempty} data-empty-trash>
          <Icon name="trash" size={14} /> {t('Vider la corbeille')}
        </button>
      {/if}
    </div>
  </header>

  <div class="tlist scroll">
    {#if loading}
      <div class="empty full" aria-hidden="true">
        <span class="skeleton" style="width: 180px"></span>
      </div>
    {:else if total === 0}
      <div class="empty full">
        <Icon name="trash" size={26} stroke={1.5} />
        <h2>{t('La corbeille est vide')}</h2>
      </div>
    {:else}
      {@render children()}
    {/if}
  </div>
</section>

<style>
  .trash-pane { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--surface); }
  .thead { padding: 18px 24px 14px; border-bottom: 1px solid var(--line); }
  /* A narrow pane (small window): the button goes under the text rather than squeezing it. */
  .top { flex-wrap: wrap; gap: 8px; }
  .said { flex: 1 1 220px; min-width: 0; }
  .thead h1 { font-size: var(--fs-h2); font-weight: 600; margin: 0 0 4px; }
  .thead .sub { margin: 0; font-size: 13px; color: var(--text-2); }
  .tlist { flex: 1; min-height: 0; overflow: auto; padding: 12px 24px 24px; display: flex; flex-direction: column; gap: 8px; }
  .empty.full { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; flex: 1; color: var(--text-3); padding: 48px 24px; text-align: center; }
  .empty.full h2 { font-size: 15px; font-weight: 500; margin: 0; color: var(--text-2); }
</style>
