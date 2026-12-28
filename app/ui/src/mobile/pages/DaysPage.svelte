<script lang="ts">
  // « Notes du jour » (#1178): the days, latest first, under a heading for each month, filtered as « Notes » is.
  import { onMount, untrack } from 'svelte';
  import { onEvent } from '../../lib/api';
  import { monthName } from '../../lib/dayNote.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { useFolders } from '../../lib/memoFolders.svelte';
  import Empty from '../components/Empty.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import NoteLine from '../components/NoteLine.svelte';
  import { grouped, whenAlone } from '../days';
  import type { Entry } from '../nav.svelte';
  import { DayList, placeFilter } from '../noteList.svelte';
  import { nearEnd } from '../seen';

  let { entry }: { entry: Entry } = $props();
  const list = new DayList();
  const months = $derived(grouped(list.notes, (m) => monthName(m.day!)));

  $effect(() => {
    const f = placeFilter();
    untrack(() => void list.load(f));
  });
  onMount(() => {
    const offs = [useFolders(), onEvent('steno://memos', (ev) => list.changed(ev))];
    return () => {
      for (const off of offs) off();
      list.stop();
    };
  });
</script>

<NavBar {entry} />
<h1 class="t1">{t('Notes du jour')}</h1>
{#if !list.loaded}
  <Late />
{:else if !list.notes.length}
  <Empty icon="calendar" title={t('Aucune note ne correspond.')} />
{:else}
  {#each months as g (g.name)}
    <h2 class="st up">{g.name}</h2>
    <ul class="plain lst">{#each g.items as note (note.id)}<NoteLine {note} when={whenAlone(note.updated_at)} />{/each}</ul>
  {/each}
  <!-- Made again after each page, so that an end still in sight brings the next one. -->
  {#if list.more}{#key list.notes.length}<div use:nearEnd={() => list.next()} style="height: 1px"></div>{/key}{/if}
{/if}
