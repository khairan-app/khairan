<script lang="ts">
  // « Corbeille » at the bottom of the meetings list, with how many meetings are in it (#1258).
  import { onMount } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { href } from '../../lib/router.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { t } from '../../lib/i18n.svelte';

  let { selected }: { selected: boolean } = $props();

  let total = $state(0);
  async function count() {
    try {
      total = (await api.listTrashedMeetings({ limit: 1 })).total;
    } catch {
      // The link stays, without a number.
    }
  }
  onMount(() => {
    void count();
    return onEvent('steno://meetings', () => void count());
  });
</script>

<footer>
  <a class:sel={selected} href={href('/meetings/trash')} aria-current={selected ? 'true' : undefined} data-meetings-trash-link>
    <Icon name="trash" size={14} />
    <span class="grow">{t('Corbeille')}</span>
    {#if total > 0}<span class="count" data-meetings-trash-count>{total}</span>{/if}
  </a>
</footer>

<style>
  footer { border-top: 1px solid var(--line); padding: 8px 10px; }
  a {
    display: flex; align-items: center; gap: 8px; padding: 7px 10px; border-radius: 8px;
    text-decoration: none; color: var(--text-2); font-size: 13px; font-weight: 500;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  a:hover { background: var(--hover); color: var(--text); }
  a.sel { background: var(--surface); color: var(--text); box-shadow: 0 0 0 1px var(--accent-line); }
  .count {
    display: inline-flex; align-items: center; height: 19px; padding: 0 7px; border-radius: var(--r-pill);
    background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); font-size: var(--fs-micro); color: var(--text-2);
  }
</style>
