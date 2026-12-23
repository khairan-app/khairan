<script lang="ts">
  // The devices linked to this computer: how the sync goes with each one, and « Retirer ».
  import { api } from '../../lib/api';
  import { deviceLine } from '../../lib/deviceSync';
  import { applySync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncDevice } from '../../lib/types';
  import { confirmDialog, refocusList, toast } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let { devices }: { devices: DeviceSyncDevice[] } = $props();
  let list: HTMLElement | undefined = $state();

  async function remove(d: DeviceSyncDevice) {
    const ok = await confirmDialog({
      title: t('Retirer « {name} » ?', { name: d.name }),
      message: t('Les notes et les réunions déjà sur cet appareil y restent. Il n’en recevra plus de nouvelles.'),
      confirm: t('Retirer'),
      danger: true,
    });
    if (!ok) return;
    const way = list?.closest('section');
    const index = devices.findIndex((x) => x.id === d.id);
    if (!(await applySync(() => api.deviceSyncRemoveDevice(d.id)))) return;
    toast(t('« {name} » est retiré.', { name: d.name }));
    // The focused button went with its device: focus the next one's, else what the block starts with.
    await refocusList(way, '[data-remove]', index);
    await refocusList(way, 'input, button', 0);
  }
</script>

<ul aria-label={t('Appareils reliés')} bind:this={list}>
  {#each devices as d (d.id)}
    <li data-device={d.id}>
      <Icon name={d.type === 'phone' ? 'mobile' : 'laptop'} size={18} />
      <div class="grow">
        <p class="name">{d.name}</p>
        <p class="line" class:err={!!d.error}>{deviceLine(d)}</p>
      </div>
      <button type="button" class="btn sm" data-remove onclick={() => remove(d)} aria-label={t('Retirer {name}', { name: d.name })}>{t('Retirer')}</button>
    </li>
  {/each}
</ul>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid var(--line); }
  li > :global(.icon) { color: var(--text-2); }
  .name { font-weight: 600; overflow-wrap: anywhere; }
  .line { margin-top: 1px; font-size: var(--fs-ui); line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
  .err { color: var(--err-text); }
</style>
