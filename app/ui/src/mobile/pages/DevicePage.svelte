<script lang="ts">
  // One of the devices this phone is linked to: since when it was last seen, and taking it out.
  import { api } from '../../lib/api';
  import { dayLabel } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import NavBar from '../components/NavBar.svelte';
  import Row from '../components/Row.svelte';
  import { pop, type Entry } from '../nav.svelte';
  import { time } from '../numbers';
  import { putSync, sync } from '../sync.svelte';
  import { deviceLine, versionLine } from '../syncWords';

  let { entry, id }: { entry: Entry; id: string } = $props();
  const device = $derived(sync.status?.devices.find((d) => d.id === id));
  const on = $derived(!!sync.status?.direct.on);
  const version = $derived(device ? versionLine(device) : null);
  let busy = $state(false);

  async function remove(name: string) {
    if (busy) return;
    const ok = await confirmDialog({
      title: t('Retirer « {name} » ?', { name }),
      message: t('Les notes et les réunions déjà sur cet appareil y restent. Il n’en recevra plus de nouvelles.'),
      confirm: t('Retirer'),
      danger: true,
    });
    if (!ok) return;
    busy = true;
    try {
      const status = await api.deviceSyncRemoveDevice(id);
      await pop({ key: entry.key });
      putSync(status);
      toast(t('« {name} » est retiré.', { name }), 'ok');
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
</script>

<NavBar {entry} />
{#if device}
  <h1 class="t1 inner">{device.name}</h1>
  <dl class="cd">
    <div><dt>{t('État')}</dt><dd>{on ? deviceLine(device, sync.looking) : t('La synchronisation est coupée')}</dd></div>
    <div><dt>{t('Vu pour la dernière fois')}</dt><dd>{device.last_at ? `${dayLabel(device.last_at)} · ${time(device.last_at)}` : t('Jamais')}</dd></div>
  </dl>
  {#if version}<div class="inf"><Ico name="info" size={20} /><p>{version}</p></div>{/if}
  <div class="cd gone"><Row icon="x" label={t('Retirer cet appareil')} sub={t('Ce qu’il a déjà y reste')} danger disabled={busy} onclick={() => void remove(device.name)} /></div>
{:else}
  <Empty icon="laptop" title={t('Cet appareil n’est plus relié.')} />
{/if}

<style>
  dl { margin: 13px var(--side) 0; }
  dl > div { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: baseline; gap: 2px 14px; padding: 14px; font-size: 1.6rem; line-height: 1.35; }
  dt { font-weight: 500; }
  dd { margin: 0; color: var(--text-2); overflow-wrap: anywhere; }
  .gone { margin-top: 13px; }
</style>
