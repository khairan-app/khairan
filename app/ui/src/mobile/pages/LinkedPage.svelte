<script lang="ts">
  // Just linked: how far the first exchange is, what it brings, and what stays on the computer.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import ExchangeCard from '../components/ExchangeCard.svelte';
  import Ico from '../components/Ico.svelte';
  import { keepScreenOn } from '../native';
  import { nav, restart } from '../nav.svelte';
  import { sync } from '../sync.svelte';
  import { isFirst, mainDevice } from '../syncWords';

  const device = $derived(mainDevice(sync.status?.devices ?? []));
  const going = $derived(isFirst(sync.status));

  // The first exchange waits while the phone sleeps: its screen stays on until the end, on this page only.
  $effect(() => void keepScreenOn(going).catch(() => {}));
  onMount(() => () => void keepScreenOn(false).catch(() => {}));

  function start() {
    nav.instant = false;
    restart('today');
    nav.tab = 'today';
  }
</script>

{#snippet kept(icon: string, title: string, text: string, comes: boolean)}
  <li class="rw"><i class:stays={!comes}><Ico name={icon} size={19} stroke={1.8} /></i><span><b>{title}</b><small>{text}</small></span></li>
{/snippet}

<div class="linked">
  <header>
    <div class="two" aria-hidden="true"><i><Ico name="laptop" size={34} stroke={1.5} /></i><i class="ok"><Ico name="check" size={19} stroke={2.8} /></i><i><Ico name="phonedev" size={34} stroke={1.5} /></i></div>
    <h1>{t('Relié à {name}', { name: device?.name ?? t('votre ordinateur') })}</h1>
    <p>{device?.via === 'tailscale' ? t('Par Tailscale, chiffré d’un appareil à l’autre.') : t('Par le Wi-Fi, chiffré d’un appareil à l’autre.')}</p>
  </header>
  <div class="far"><ExchangeCard /></div>
  <h2 class="st">{t('Ce qui arrive sur ce téléphone')}</h2>
  <ul class="plain cd">
    {@render kept('project', t('Projets et dossiers'), t('Rangés comme sur l’ordinateur'), true)}
    {@render kept('notes', t('Notes'), t('Avec leurs photos et leurs fichiers'), true)}
    {@render kept('meetings', t('Réunions terminées'), t('Compte rendu, actions, transcription'), true)}
  </ul>
  <h2 class="st">{t('Ce qui reste sur l’ordinateur')}</h2>
  <ul class="plain cd">
    {@render kept('speaker', t('Le son des réunions'), t('Et les apartés'), false)}
    {@render kept('lock', t('Tout ce qui est confidentiel'), t('Notes, réunions et projets'), false)}
  </ul>
  <div class="end"><button type="button" class="bt big pri" onclick={start}>{t('Commencer')}</button></div>
</div>

<style>
  .linked { display: flex; flex-direction: column; min-height: 100%; padding-top: calc(var(--safe-t) + 22px); }
  header { padding: 0 var(--side); text-align: center; }
  .two { display: flex; justify-content: center; align-items: center; gap: 15px; color: var(--accent-text); }
  .two i { display: grid; place-items: center; width: 62px; height: 62px; border-radius: 19px; background: var(--accent-soft-2); }
  .two .ok { width: 30px; height: 30px; border-radius: 50%; background: var(--accent); color: var(--accent-ink); }
  h1 { margin-top: 18px; font: 700 2.6rem / 1.23 var(--font-display); letter-spacing: -0.02em; overflow-wrap: anywhere; }
  header p { margin-top: 6px; font-size: 1.55rem; line-height: 1.45; color: var(--text-2); }
  .far { margin-top: 20px; }
  .stays { background: var(--surface-3) !important; color: var(--text-2) !important; }
  .end { position: sticky; bottom: 0; margin-top: auto; padding: 16px var(--side) calc(var(--safe-b) + 8px); background: linear-gradient(180deg, transparent, var(--bg) 16px); }
  .end .bt { width: 100%; }
</style>
