<script lang="ts">
  // The field at the top of Settings (#1320): ↑ ↓ and Enter act on the results, Escape empties it.
  import Icon from '../../lib/components/Icon.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { SettingsSearch } from './search.svelte';

  let { search }: { search: SettingsSearch } = $props();

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    if (e.key === 'Escape' && search.query) search.query = '';
    else if (e.key === 'ArrowDown' && search.on) search.move(1);
    else if (e.key === 'ArrowUp' && search.on) search.move(-1);
    else if (e.key === 'Enter' && search.on) search.choose(search.results[search.active]);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<span class="find">
  <Icon name="search" size={14} />
  <input
    class="input"
    type="text"
    role="combobox"
    aria-label={t('Chercher un réglage')}
    placeholder={t('Chercher un réglage')}
    aria-expanded={search.on}
    aria-controls="settings-found"
    aria-autocomplete="list"
    aria-activedescendant={search.on && search.results.length ? `found-${search.results[search.active]?.id}` : undefined}
    autocomplete="off"
    spellcheck="false"
    bind:value={search.query}
    oninput={() => (search.active = 0)}
    {onkeydown}
  />
</span>

<style>
  .find { position: relative; display: flex; align-items: center; flex: 0 1 220px; min-width: 120px; color: var(--text-3); }
  .find :global(.icon) { position: absolute; left: 9px; pointer-events: none; }
  .find input { width: 100%; height: 28px; padding-left: 30px; font-size: var(--fs-meta); }
</style>
