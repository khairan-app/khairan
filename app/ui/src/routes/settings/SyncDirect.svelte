<script lang="ts">
  // « En direct entre vos appareils »: its switch, the devices linked to this computer, and the two ways
  // to link one more computer: give it a code made here, or paste here the one it made.
  import { api } from '../../lib/api';
  import { applySync, deviceSync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncDevice, DeviceSyncStatus } from '../../lib/types';
  import { refocusList, toast } from '../../lib/ui.svelte';
  import SyncCode from './SyncCode.svelte';
  import SyncDevices from './SyncDevices.svelte';
  import SyncJoin from './SyncJoin.svelte';
  import SyncWay from './SyncWay.svelte';

  let { status }: { status: DeviceSyncStatus | null } = $props();

  const on = $derived(!!status?.direct.on && !status.paused);
  let open = $state<'code' | 'join' | null>(null);
  let body: HTMLElement | undefined = $state();
  // Turned off meanwhile: turned on again, it starts with nothing open.
  $effect(() => {
    if (!on) open = null;
  });

  async function toggle(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget;
    await applySync(() => api.deviceSyncSetDirect(box.checked));
    // What the core says, not what was clicked.
    box.checked = deviceSync.status?.direct.on ?? false;
  }

  async function close(from: 'code' | 'join') {
    open = null;
    await refocusList(body, `[data-open='${from}']`, 0);
  }
  function linked(device: DeviceSyncDevice) {
    toast(t('« {name} » est relié.', { name: device.name }));
    void close('code');
  }
</script>

<SyncWay id="sync-direct" title={t('En direct entre vos appareils')} what={t('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs. Chiffré d’un appareil à l’autre.')} used={on} paused={!!status?.paused}>
  {#snippet control()}
    <input class="switch" type="checkbox" role="switch" checked={on} disabled={!status} onchange={toggle} aria-labelledby="sync-direct-title" aria-describedby="sync-direct-what" />
  {/snippet}
  {#if status && on}
    <div class="body" bind:this={body}>
      {#if status.direct.error}<p class="err" role="status">{status.direct.error}</p>{/if}
      {#if status.devices.length}<SyncDevices devices={status.devices} />{/if}
      {#if open === 'code'}
        <SyncCode addresses={status.direct.addresses} devices={status.devices} onlinked={linked} onclose={() => close('code')} />
      {:else if open === 'join'}
        <SyncJoin linked={status.devices.length > 0} onclose={() => close('join')} />
      {:else}
        <div class="row wrap links">
          <button type="button" class="btn" data-open="code" onclick={() => (open = 'code')}>{t('Relier un autre ordinateur')}</button>
          <button type="button" class="btn" data-open="join" onclick={() => (open = 'join')}>{t('Relier cet ordinateur à un autre')}</button>
        </div>
      {/if}
      <p class="name">{t('Vos autres appareils voient cet ordinateur sous le nom « {name} ».', { name: status.name })}</p>
    </div>
  {/if}
</SyncWay>

<style>
  .links { padding-top: 12px; border-top: 1px solid var(--line); }
  .body > :global(:first-child) { margin-top: 12px; }
  .err { margin-bottom: 10px; font-size: var(--fs-ui); line-height: 1.45; color: var(--err-text); overflow-wrap: anywhere; }
  .name { margin-top: 12px; font-size: var(--fs-meta); line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
</style>
