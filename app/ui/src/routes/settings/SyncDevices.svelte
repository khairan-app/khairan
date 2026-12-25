<script lang="ts">
  // The devices linked to this computer: how the sync goes with each one, and « Retirer ».
  import { api } from '../../lib/api';
  import { deviceLine, versionLine } from '../../lib/deviceSync';
  import { applySync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncDevice } from '../../lib/types';
  import { confirmDialog, refocusList, toast } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let { devices, space }: { devices: DeviceSyncDevice[]; /** They meet in an online space too. */ space: boolean } = $props();
  let list: HTMLElement | undefined = $state();

  async function remove(d: DeviceSyncDevice) {
    const ok = await confirmDialog({
      title: t('Retirer « {name} » ?', { name: d.name }),
      message: [
        t('Les notes et les réunions déjà sur cet appareil y restent. Il n’en recevra plus de nouvelles.'),
        // It keeps the key of the files there (SECURITY.md): only the service can keep it away from them.
        space ? t('S’il n’est plus à vous, retirez-lui aussi l’accès à votre espace en ligne, dans les réglages de ce service.') : '',
      ].join(' ').trim(),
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
    {@const version = versionLine(d)}
    <li data-device={d.id}>
      <Icon name={d.type === 'phone' ? 'mobile' : 'laptop'} size={18} />
      <div class="grow">
        <p class="name">{d.name}</p>
        <p class="line" class:err={!!d.error}>{deviceLine(d)}</p>
        {#if version}<p class="line">{version}</p>{/if}
      </div>
      <button type="button" class="btn sm" data-remove onclick={() => remove(d)} aria-label={t('Retirer {name}', { name: d.name })}>{t('Retirer')}</button>
    </li>
  {/each}
</ul>
{#if devices.some((d) => d.type === 'phone')}<p class="note">{t('Un téléphone se synchronise quand Khairan y est ouvert.')}</p>{/if}

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid var(--line); }
  li > :global(.icon) { color: var(--text-2); }
  .name { font-weight: 600; overflow-wrap: anywhere; }
  .line { margin-top: 1px; font-size: var(--fs-ui); line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
  .err { color: var(--err-text); }
  .note { margin: 0 0 12px; font-size: var(--fs-meta); line-height: 1.45; color: var(--text-2); }
</style>
