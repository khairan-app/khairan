<script lang="ts">
  // « En direct entre vos appareils »: its switch, the devices linked to this computer, and how to link one
  // more.
  import { api } from '../../lib/api';
  import { applySync, deviceSync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncStatus } from '../../lib/types';
  import SyncLinks from './SyncLinks.svelte';
  import SyncWay from './SyncWay.svelte';

  let { status }: { status: DeviceSyncStatus | null } = $props();

  const on = $derived(!!status?.direct.on && !status.paused);

  async function toggle(e: Event & { currentTarget: HTMLInputElement }) {
    const box = e.currentTarget;
    await applySync(() => api.deviceSyncSetDirect(box.checked));
    // What the core says, not what was clicked.
    box.checked = deviceSync.status?.direct.on ?? false;
  }
</script>

<SyncWay id="sync-direct" title={t('En direct entre vos appareils')} what={t('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs. Chiffré d’un appareil à l’autre.')} used={on} paused={!!status?.paused}>
  {#snippet control()}
    <input class="switch" type="checkbox" role="switch" checked={on} disabled={!status} onchange={toggle} aria-labelledby="sync-direct-title" aria-describedby="sync-direct-what" />
  {/snippet}
  {#if status && on}
    {#if status.direct.error}<p class="err" role="status">{status.direct.error}</p>{/if}
    <SyncLinks {status} />
  {/if}
</SyncWay>

<style>
  .err { margin-top: 12px; font-size: var(--fs-ui); line-height: 1.45; color: var(--err-text); overflow-wrap: anywhere; }
</style>
