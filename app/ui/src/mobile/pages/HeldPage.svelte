<script lang="ts">
  // What was deleted elsewhere and waits for the user: one by one, to be looked at before the answer.
  import { onMount } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { dayLabel } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncHeldItem } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import Empty from '../components/Empty.svelte';
  import HeldCard from '../components/HeldCard.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import { push, type Entry } from '../nav.svelte';
  import { nearEnd } from '../seen';
  import { sync } from '../sync.svelte';

  let { entry }: { entry: Entry } = $props();
  /** Drawn a hundred at a time: a whole computer may have been emptied. */
  const STEP = 100;
  let items = $state.raw<DeviceSyncHeldItem[] | null>(null);
  let room = $state(STEP);
  const ICONS = { note: 'notes', meeting: 'meetings', project: 'project', folder: 'folder' };
  const KINDS = $derived({ note: t('Note'), meeting: t('Réunion'), project: t('Projet'), folder: t('Dossier') });

  let seq = 0;
  async function load() {
    const my = ++seq;
    try {
      const read = await api.deviceSyncHeldItems();
      if (my === seq) items = read;
    } catch (e) {
      items ??= [];
      toastError(e);
    }
  }
  onMount(() => {
    void load();
    return onEvent('steno://device-sync', () => void load());
  });
  const untitled = (x: DeviceSyncHeldItem) => x.title || (x.kind === 'meeting' ? t('Réunion sans titre') : t('Sans titre'));
  function open(x: DeviceSyncHeldItem) {
    if (x.kind === 'note') push({ kind: 'note', id: Number(x.id) });
    else push({ kind: 'meeting', id: x.id });
  }
</script>

{#snippet what(x: DeviceSyncHeldItem)}
  <i><Ico name={ICONS[x.kind]} size={19} stroke={1.8} /></i><span><b>{untitled(x)}</b><small>{x.at ? dayLabel(x.at) : KINDS[x.kind]}</small></span>
{/snippet}

<NavBar {entry} />
<h1 class="t1 inner">{t('Suppressions')}</h1>
{#if !sync.status?.held}
  <Empty icon="trash" title={t('Aucune suppression n’attend votre réponse.')} />
{:else}
  <HeldCard status={sync.status} list={false} />
  {#if !items}
    <Late />
  {:else}
    <ul class="plain cd list">
      {#each items.slice(0, room) as x (`${x.kind} ${x.id}`)}
        <li>
          {#if x.kind === 'note' || x.kind === 'meeting'}
            <button type="button" class="rw" onclick={() => open(x)}>{@render what(x)}<span class="v"><Ico name="chevron" size={16} stroke={2} /></span></button>
          {:else}
            <div class="rw">{@render what(x)}</div>
          {/if}
        </li>
      {/each}
    </ul>
    {#if items.length > room}{#key room}<div use:nearEnd={() => (room += STEP)} style="height: 1px"></div>{/key}{/if}
  {/if}
{/if}

<style>
  .list { margin-top: 13px; }
  b { overflow-wrap: anywhere; }
</style>
