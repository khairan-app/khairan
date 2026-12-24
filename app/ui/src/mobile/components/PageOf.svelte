<script lang="ts">
  import type { Entry } from '../nav.svelte';
  import ExamplePage from '../pages/ExamplePage.svelte';
  import HistoryPage from '../pages/HistoryPage.svelte';
  import MeetingPage from '../pages/MeetingPage.svelte';
  import NotePage from '../pages/NotePage.svelte';
  import SearchPage from '../pages/SearchPage.svelte';
  import SettingsPage from '../pages/SettingsPage.svelte';
  import TrashPage from '../pages/TrashPage.svelte';
  let { entry }: { entry: Entry } = $props();
</script>

{#if entry.page.kind === 'note'}<NotePage {entry} page={entry.page} />
{:else if entry.page.kind === 'history'}<HistoryPage {entry} id={entry.page.id} />
{:else if entry.page.kind === 'meeting'}<MeetingPage {entry} page={entry.page} />
{:else if entry.page.kind === 'example'}<ExamplePage {entry} />
{:else if entry.page.kind === 'search'}<SearchPage {entry} page={entry.page} />
{:else if entry.page.kind === 'trash'}<TrashPage {entry} of={entry.page.of} />
{:else}<SettingsPage {entry} part={entry.page.part} />{/if}
