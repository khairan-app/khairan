<script lang="ts">
  // The top of a page opened from another: the way back, named on iPhone, an arrow on Android.
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { back, nav, viewOf, wayBack, type Entry, type Tab } from '../nav.svelte';
  import { pageName } from '../pageName';
  import { isAndroid } from '../system.svelte';
  import Ico from './Ico.svelte';

  let { entry, children }: { entry: Entry; children?: Snippet } = $props();
  const tab = $derived((Object.keys(nav.piles) as Tab[]).find((x) => nav.piles[x].some((e) => e.key === entry.key)) ?? nav.tab);
  const before = $derived.by(() => {
    const i = nav.piles[tab].findIndex((e) => e.key === entry.key);
    return pageName(i > 0 ? nav.piles[tab][i - 1].page : null, tab);
  });
  /** Beside the list it was chosen in, there is nothing to go back to. */
  const alone = $derived.by(() => {
    const { list, page } = viewOf(tab);
    const pile = nav.piles[tab];
    return list !== null && page !== null && pile[page].key === entry.key && wayBack(tab)?.key !== entry.key;
  });
</script>

<div class="pg-top pg-nav" class:first={alone}>
  {#if !alone}<button type="button" class="bk tap" aria-label={t('Retour : {page}', { page: before })} onclick={() => back()}>
    {#if isAndroid}<Ico name="arrowleft" size={24} stroke={1.9} />{:else}<Ico name="back" size={23} stroke={2.2} /><span>{before}</span>{/if}
  </button>{:else}<span></span>{/if}
  <div class="rbs">{@render children?.()}</div>
</div>
