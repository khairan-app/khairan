<script lang="ts">
  // The top of a page opened from another: the way back, named on iPhone, an arrow on Android.
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { back, nav, type Entry } from '../nav.svelte';
  import { pageName } from '../pageName';
  import { isAndroid } from '../system.svelte';
  import Ico from './Ico.svelte';

  let { entry, children }: { entry: Entry; children?: Snippet } = $props();
  const before = $derived.by(() => {
    for (const [tab, pile] of Object.entries(nav.piles)) {
      const i = pile.findIndex((e) => e.key === entry.key);
      if (i >= 0) return pageName(i > 0 ? pile[i - 1].page : null, tab as typeof nav.tab);
    }
    return '';
  });
</script>

<div class="pg-top pg-nav">
  <button type="button" class="bk tap" aria-label={t('Retour : {page}', { page: before })} onclick={() => back()}>
    {#if isAndroid}<Ico name="arrowleft" size={24} stroke={1.9} />{:else}<Ico name="back" size={23} stroke={2.2} /><span>{before}</span>{/if}
  </button>
  <div class="rbs">{@render children?.()}</div>
</div>
