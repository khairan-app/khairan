<script lang="ts">
  // The devices linked to this computer, and the two ways to link one more: give it a code made here, or
  // paste here the one another computer made. In the block of the direct way, or in the online space's when
  // that one is off.
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncDevice, DeviceSyncStatus } from '../../lib/types';
  import { refocusList, toast } from '../../lib/ui.svelte';
  import SyncCode from './SyncCode.svelte';
  import SyncDevices from './SyncDevices.svelte';
  import SyncJoin from './SyncJoin.svelte';

  let { status }: { status: DeviceSyncStatus } = $props();

  let open = $state<'code' | 'join' | null>(null);
  let root: HTMLElement | undefined = $state();

  async function close(from: 'code' | 'join') {
    open = null;
    await refocusList(root, `[data-open='${from}']`, 0);
  }
  function linked(device: DeviceSyncDevice | undefined) {
    toast(device ? t('« {name} » est relié.', { name: device.name }) : t('L’autre ordinateur est relié.'));
    void close('code');
  }
</script>

<div class="devices" bind:this={root}>
  {#if status.devices.length}<SyncDevices devices={status.devices} space={status.space !== null} />{/if}
  {#if open === 'code'}
    <SyncCode addresses={status.direct.addresses} space={status.space !== null} told={status.code} devices={status.devices} onlinked={linked} onclose={() => close('code')} />
  {:else if open === 'join'}
    <SyncJoin linked={status.devices.length > 0} onclose={() => close('join')} />
  {:else}
    <div class="row wrap links">
      <button type="button" class="btn" data-open="code" onclick={() => (open = 'code')}>{t('Relier un autre appareil')}</button>
      <button type="button" class="btn" data-open="join" onclick={() => (open = 'join')}>{t('Relier cet ordinateur à un autre')}</button>
    </div>
  {/if}
  <p class="name">{t('Vos autres appareils voient cet ordinateur sous le nom « {name} ».', { name: status.name })}</p>
</div>

<style>
  .devices { margin-top: 12px; }
  .links { padding-top: 12px; border-top: 1px solid var(--line); }
  .name { margin-top: 12px; font-size: var(--fs-meta); line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
</style>
