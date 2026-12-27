<script lang="ts">
  import type { Entry } from '../nav.svelte';
  import DaysPage from '../pages/DaysPage.svelte';
  import ExamplePage from '../pages/ExamplePage.svelte';
  import HistoryPage from '../pages/HistoryPage.svelte';
  import MeetingPage from '../pages/MeetingPage.svelte';
  import NotePage from '../pages/NotePage.svelte';
  import SearchPage from '../pages/SearchPage.svelte';
  import SettingsPage from '../pages/SettingsPage.svelte';
  import ActionPage from '../pages/ActionPage.svelte';
  import TrashPage from '../pages/TrashPage.svelte';
  import DevicePage from '../pages/DevicePage.svelte';
  import ImportPage from '../pages/ImportPage.svelte';
  import HeldPage from '../pages/HeldPage.svelte';
  import LinkedPage from '../pages/LinkedPage.svelte';
  import LinkPage from '../pages/LinkPage.svelte';
  import SyncPage from '../pages/SyncPage.svelte';
  let { entry }: { entry: Entry } = $props();
</script>

{#if entry.page.kind === 'note'}<NotePage {entry} page={entry.page} />
{:else if entry.page.kind === 'history'}<HistoryPage {entry} id={entry.page.id} />
{:else if entry.page.kind === 'days'}<DaysPage {entry} />
{:else if entry.page.kind === 'meeting'}<MeetingPage {entry} page={entry.page} />
{:else if entry.page.kind === 'example'}<ExamplePage {entry} />
{:else if entry.page.kind === 'search'}<SearchPage {entry} page={entry.page} />
{:else if entry.page.kind === 'trash'}<TrashPage {entry} of={entry.page.of} />
{:else if entry.page.kind === 'link'}<LinkPage {entry} />
{:else if entry.page.kind === 'linked'}<LinkedPage />
{:else if entry.page.kind === 'sync'}<SyncPage {entry} />
{:else if entry.page.kind === 'device'}<DevicePage {entry} id={entry.page.id} />
{:else if entry.page.kind === 'import'}<ImportPage {entry} project={entry.page.project} folder={entry.page.folder} />
{:else if entry.page.kind === 'held'}<HeldPage {entry} />
{:else if entry.page.kind === 'action'}<ActionPage {entry} page={entry.page} />
{:else}<SettingsPage {entry} part={entry.page.part} />{/if}
