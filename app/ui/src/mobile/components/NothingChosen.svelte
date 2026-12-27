<script lang="ts">
  // Beside a list, before anything in it is chosen: what to do from here.
  import { t } from '../../lib/i18n.svelte';
  import type { Page, Tab } from '../nav.svelte';
  import { writeNote } from '../noteActions';
  import { rec } from '../recording.svelte';
  import { sheets } from '../sheets.svelte';
  import Empty from './Empty.svelte';
  import Ico from './Ico.svelte';

  /** `list`: the page the list is on, `null` for the tab's own. */
  let { tab, list }: { tab: Tab; list: Page | null } = $props();
</script>

{#if list?.kind === 'search'}
  <Empty icon="search" title={t('Choisissez un résultat, il s’ouvre ici.')} />
{:else if list && list.kind !== 'days'}
  <Empty icon="settings" title={t('Choisissez un réglage, il s’ouvre ici.')} />
{:else if tab === 'notes' || list?.kind === 'days'}
  <Empty icon="notes" title={t('Choisissez une note, elle s’ouvre ici.')}><button type="button" class="bt pri" onclick={() => writeNote()}><Ico name="notes" size={19} stroke={1.8} />{t('Écrire une note')}</button></Empty>
{:else if tab === 'meetings'}
  <Empty icon="meetings" title={t('Choisissez une réunion, elle s’ouvre ici.')}>
    {#if !rec.meeting}<button type="button" class="bt pri" onclick={() => (sheets.record = {})}><Ico name="mic" size={19} stroke={1.8} />{t('Enregistrer une réunion')}</button>{/if}
  </Empty>
{:else}
  <Empty icon="actions" title={t('Choisissez une action, elle s’ouvre ici avec sa réunion.')} />
{/if}

<style>
  .bt { margin-top: 20px; }
</style>
