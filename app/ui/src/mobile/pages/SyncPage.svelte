<script lang="ts">
  // « Synchronisation »: how it goes with each computer, « Synchroniser maintenant », and leaving.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncStatus } from '../../lib/types';
  import { choiceDialog, confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import ExchangeCard from '../components/ExchangeCard.svelte';
  import HeldCard from '../components/HeldCard.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import Row from '../components/Row.svelte';
  import { filesAnyNetwork, localNetwork, openAppSettings } from '../native';
  import { push, type Entry } from '../nav.svelte';
  import { putSync, readSync, sync, syncNow } from '../sync.svelte';
  import { deviceLine, filesWords, isFirst, isLinked, mainDevice, versionLine } from '../syncWords';
  import { isAndroid } from '../system.svelte';

  let { entry }: { entry: Entry } = $props();
  const status = $derived(sync.status);
  const linked = $derived(isLinked(status));
  const name = $derived(mainDevice(status?.devices ?? [])?.name ?? '');
  let busy = $state(false);
  /** Android 17: the user said no. An iPhone does not tell. */
  let refused = $state(false);

  onMount(() => {
    const look = () => {
      if (document.visibilityState === 'visible') void localNetwork(false).then((s) => (refused = s === 'denied'), () => {});
    };
    look();
    document.addEventListener('visibilitychange', look);
    return () => document.removeEventListener('visibilitychange', look);
  });

  /** One at a time: a second tap waits for the first to end. */
  async function run(what: () => Promise<DeviceSyncStatus>): Promise<boolean> {
    if (busy) return false;
    busy = true;
    try {
      putSync(await what());
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      busy = false;
    }
  }
  const link = () => push({ kind: 'link' });
  /** The code of a computer of another group would take this phone out of its own. */
  async function another() {
    const answer = await choiceDialog({
      title: t('Relier un autre appareil'),
      message: t('Sur {name}, ouvrez Réglages › Synchronisation et reliez l’autre ordinateur : il apparaîtra ici tout seul. Si ce téléphone vise le code d’un autre ordinateur, il quittera les appareils auxquels il est déjà relié.', { name }),
      confirm: t('Compris'),
      alternative: t('Viser un autre code'),
    });
    if (answer === 'alternative') link();
  }
  async function leave() {
    const ok = await confirmDialog({
      title: t('Ne plus synchroniser ce téléphone ?'),
      message: t('Ce qui est déjà ici y reste, et ce qui est sur vos autres appareils aussi. Plus rien ne sera échangé.'),
      confirm: t('Ne plus synchroniser'),
      danger: true,
    });
    if (ok && (await run(() => api.deviceSyncLeave()))) toast(t('Ce téléphone n’est plus synchronisé.'), 'ok');
  }
  const settings = () => void openAppSettings().catch(toastError);
</script>

{#snippet warn(title: string, text: string)}
  <div class="inf bad" role="status"><Ico name="warn" size={20} /><div><b>{title}</b><p>{text}</p></div></div>
{/snippet}

<NavBar {entry} />
<h1 class="t1 inner">{t('Synchronisation')}</h1>
<div class="inf"><Ico name="shield" size={20} /><p>{t('Ce qui est confidentiel ne part jamais. Le son de vos enregistrements non plus : seul leur texte est synchronisé.')}</p></div>

{#if !status}
  {#if sync.unread}
    {@render warn(t('Khairan n’a pas pu lire l’état de la synchronisation.'), '')}
    <button type="button" class="bt wide" onclick={() => void readSync()}>{t('Réessayer')}</button>
  {:else}
    <Late />
  {/if}
{:else}
  {#if status.paused === 'removed'}
    {@render warn(t('Ce téléphone a été retiré depuis un autre appareil'), t('Vos notes et vos réunions restent ici, mais elles ne sont plus échangées.'))}
  {:else if status.paused}
    {@render warn(t('Ces données viennent d’un autre téléphone.'), t('La synchronisation s’est arrêtée pour ne pas confondre les deux. Rien n’est perdu : reliez à nouveau ce téléphone pour la reprendre.'))}
  {/if}
  {#if status.held}<HeldCard {status} />{/if}
  {#if isFirst(status)}<div class="far"><ExchangeCard /></div>{/if}
  {#if refused}
    {@render warn(t('Khairan n’a pas accès au réseau local, par où passe la synchronisation.'), '')}
    <button type="button" class="bt wide" onclick={settings}>{t('Ouvrir les réglages')}</button>
  {/if}

  <div class="cd ways" class:lit={linked}>
    {#if linked}
      <button type="button" class="way" role="switch" aria-checked={status.direct.on} disabled={busy} onclick={() => void run(() => api.deviceSyncSetDirect(!status.direct.on))}>
        <span><b>{t('En direct entre vos appareils')}</b><small>{t('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs.')}</small></span><i class="sw"></i>
      </button>
      {#if status.direct.error}<p class="err">{status.direct.error}</p>{/if}
      {#each status.devices as d (d.id)}
        {@const on = status.direct.on && (d.state === 'up_to_date' || d.state === 'syncing')}
        {@const version = versionLine(d)}
        <button type="button" class="rw" data-device={d.id} onclick={() => push({ kind: 'device', id: d.id })}>
          <i class:out={!on}><Ico name={d.type === 'phone' ? 'phonedev' : 'laptop'} size={19} stroke={1.8} /></i>
          <span><b>{d.name}</b><small class="line"><i class="led" class:on></i><span>{status.direct.on ? deviceLine(d, sync.looking) : t('La synchronisation est coupée')}</span></small>{#if version}<small>{version}</small>{/if}</span>
          <span class="v"><Ico name="chevron" size={17} stroke={2} /></span>
        </button>
      {/each}
      <button type="button" class="rw more" onclick={() => void another()}><i><Ico name="qr" size={19} stroke={1.8} /></i><span><b>{t('Relier un autre appareil')}</b></span></button>
    {:else}
      <div class="way"><span><b>{t('En direct entre vos appareils')}</b><small>{t('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs.')}</small></span></div>
      <button type="button" class="rw more" onclick={link}><i><Ico name="qr" size={19} stroke={1.8} /></i><span><b>{status.paused ? t('Relier à nouveau') : t('Relier à un ordinateur')}</b></span></button>
    {/if}
  </div>
  {#if !linked && !status.paused}<p class="pp said">{t('Les notes de ce téléphone ne sont dans aucune sauvegarde en ligne. Reliez un ordinateur pour en avoir une deuxième copie.')}</p>{/if}
  {#if sync.away}
    <p class="pp said">{t('Vérifiez que l’ordinateur est allumé, que Khairan y est ouvert, et que ce téléphone est sur le même Wi-Fi ou sur Tailscale.')}{#if !isAndroid}{' '}{t('L’accès au réseau local s’autorise dans les réglages de l’iPhone.')}{/if}</p>
    {#if !isAndroid}<button type="button" class="bt wide" onclick={settings}>{t('Ouvrir les réglages')}</button>{/if}
  {/if}

  {#if linked && status.files}
    {@const { any_network } = status.files}
    {@const coming = filesWords(status.files)}
    <div class="cd ways" data-files>
      <button type="button" class="way" role="switch" aria-checked={!any_network} disabled={busy} onclick={() => void run(() => filesAnyNetwork(!any_network))}>
        <span><b>{t('Images et fichiers en Wi-Fi seulement')}</b><small>{t('Vos textes passent par tous les réseaux. Les images d’une note viennent quand vous l’ouvrez.')}</small></span><i class="sw"></i>
      </button>
      {#if coming}<p class="coming" class:err={coming.full}>{coming.text}{#if coming.full}<small>{t('Khairan garde 1 Go libre sur ce téléphone. Libérez de la place pour tout recevoir.')}</small>{/if}</p>{/if}
    </div>
  {/if}
  {#if linked}
    <div class="cd ways">
      {#if sync.isOn}<Row icon="refresh" label={sync.asking ? t('Synchronisation en cours…') : t('Synchroniser maintenant')} disabled={sync.asking} onclick={() => void syncNow()} />{/if}
      <Row icon="x" label={t('Ne plus synchroniser')} sub={t('Ce qui est déjà ici y reste')} danger disabled={busy} onclick={() => void leave()} />
    </div>
  {/if}
  <p class="pp said">{t('Tout va directement d’un appareil à l’autre, chiffré. Khairan n’a ni serveur, ni compte.')}</p>
  {#if linked}<p class="pp said">{t('Vos autres appareils voient ce téléphone sous le nom « {name} ».', { name: status.name })}</p>{/if}
{/if}

<style>
  .ways, .far { margin-top: 13px !important; }
  .lit { border-color: var(--accent-line); }
  .way { display: grid !important; grid-template-columns: minmax(0, 1fr) auto; gap: 12px; align-items: center; width: 100%; padding: 13px 14px !important; }
  .way b { display: block; font-size: 1.65rem; line-height: 1.35; font-weight: 600; }
  .way small { display: block; margin-top: 2px; font-size: 1.4rem; line-height: 1.42; color: var(--text-2); }
  .out { background: var(--surface-3) !important; color: var(--text-2) !important; }
  .rw b { overflow-wrap: anywhere; }
  .line { display: flex !important; align-items: center; gap: 6px; }
  .line > span { min-width: 0; overflow-wrap: anywhere; }
  .more { color: var(--accent-text) !important; }
  .more b { font-weight: 600; }
  .coming { margin: 0; padding: 11px 14px; font-size: 1.45rem; line-height: 1.42; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .coming small { display: block; margin-top: 2px; font-size: 1.4rem; }
  .err { margin: 0; padding: 11px 14px; font-size: 1.45rem; line-height: 1.42; color: var(--warn-text); background: var(--warn-soft); }
  .bad { background: var(--warn-soft); }
  .bad > :global(.icon) { color: var(--warn-text); }
  .bad b { font-weight: 600; }
  .said { margin-top: 13px; font-size: 1.45rem; }
</style>
