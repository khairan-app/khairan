<script lang="ts">
  // The settings found, in place of the section (#1320).
  import { t, tn } from '../../lib/i18n.svelte';
  import { settingName, settingPlace } from '../../lib/settingsIndex';
  import type { SettingsSearch } from './search.svelte';

  let { search }: { search: SettingsSearch } = $props();
  let list: HTMLElement | undefined = $state();

  $effect(() => {
    void search.active;
    list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  });
</script>

<p class="sr-only" role="status">{search.results.length ? tn(search.results.length, '{n} résultat', '{n} résultats') : ''}</p>
{#if !search.results.length}<p class="none muted" role="status">{t('Aucun réglage trouvé.')}</p>{/if}
<div class="found" class:empty={!search.results.length} id="settings-found" role="listbox" aria-label={t('Réglages trouvés')} bind:this={list}>
  {#each search.results as s, i (s.id)}
    <div
      class="opt"
      id="found-{s.id}"
      role="option"
      tabindex="-1"
      aria-selected={i === search.active}
      onpointermove={() => (search.active = i)}
      onclick={() => search.choose(s)}
      onkeydown={() => {}}
    >
      <span class="nm">{settingName(s)}</span>
      <span class="at small">{settingPlace(s)}</span>
    </div>
  {/each}
</div>

<style>
  .none { margin-top: 24px; }
  .found { margin-top: 20px; display: flex; flex-direction: column; padding: 6px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); }
  .found.empty { display: none; }
  .opt { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 16px; min-height: 36px; padding: 8px 10px; border-radius: 10px; cursor: pointer; }
  .opt[aria-selected='true'] { background: var(--accent-soft-2); box-shadow: inset 0 0 0 1px var(--accent-line); }
  .nm { font-weight: 500; color: var(--text); }
  .at { color: var(--text-2); }
</style>
