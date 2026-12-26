<script lang="ts">
  // « Montre »: what the user wants on their wrist, and what the watch may do.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { isAndroid } from '../system.svelte';
  import { chooseWatch, readWatch, watch } from '../watch.svelte';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';

  let { reminded, remind }: { reminded: boolean; remind: () => Promise<void> } = $props();
  const w = $derived(watch.now?.watch);
  const [phone, here] = $derived(isAndroid ? [t('Sans le téléphone'), t('Le son va à ce téléphone, puis s’efface de la montre')] : [t('Sans l’iPhone'), t('Le son va à cet iPhone, puis s’efface de la montre')]);
  // The system says nothing when it comes near or goes away.
  onMount(() => {
    void readWatch();
    const look = setInterval(() => document.visibilityState === 'visible' && void readWatch(), 5000);
    return () => clearInterval(look);
  });
</script>

<h1 class="t1 inner">{t('Montre')}</h1>
<div class="cd first">
  <div class="rw which">
    <i><Ico name="watch" size={19} stroke={1.8} /></i>
    <span><b>{w?.name ?? (isAndroid ? t('Votre montre') : 'Apple Watch')}</b><small>{!w ? t('Aucune montre reliée') : !w.app ? t('Khairan n’y est pas installé') : w.near ? t('À portée') : t('Hors de portée')}</small></span>
    {#if w?.app && w.near}<span class="led" aria-hidden="true"></span>{/if}
  </div>
</div>
{#if watch.now}
  {@const now = watch.now}
  <h2 class="st">{t('Au poignet')}</h2>
  <div class="cd">
    <Row icon="file" label={t('Réunions et comptes rendus')} sub={t('Le titre, l’heure, l’essentiel')} checked={now.meetings} onclick={() => void chooseWatch({ meetings: !now.meetings })} />
    <Row icon="actions" label={t('Actions à faire')} sub={t('À cocher depuis la montre')} checked={now.actions} onclick={() => void chooseWatch({ actions: !now.actions })} />
  </div>
  <h2 class="st">{t('Prévenir')}</h2>
  <div class="cd">
    <Row icon="clock" label={t('Avant une réunion')} sub={t('Quelques minutes avant, ici et à votre poignet')} checked={reminded} onclick={() => void remind()} />
    <Row icon="file" label={t('Compte rendu prêt')} sub={t('Celui que vous avez demandé, ici et à votre poignet. App fermée, il peut tarder.')} checked={now.ready} onclick={() => void chooseWatch({ ready: !now.ready })} />
    <div class="rw always"><i><Ico name="pause" size={19} stroke={1.8} /></i><span><b>{t('Enregistrement interrompu')}</b><small>{t('Toujours, pour ne rien perdre')}</small></span><Ico name="check" size={20} stroke={2.2} /></div>
  </div>
  <h2 class="st">{phone}</h2>
  <div class="cd"><Row icon="mic" label={t('Micro de la montre')} sub={here} checked={now.mic} onclick={() => void chooseWatch({ mic: !now.mic })} /></div>
{/if}
<div class="inf"><Ico name="lock" size={19} /><p>{t('Le contenu confidentiel ne va jamais sur la montre.')}</p></div>
{#if !isAndroid}
  <p class="pp said">{t('Quand Khairan est fermé sur la montre, l’iPhone lui laisse ce que montre son cadran : l’enregistrement en cours et votre prochaine réunion. Jamais rien de confidentiel, et sans passer par un serveur. Rien n’y reste si vous désactivez « Réunions et comptes rendus ».')}</p>
{:else}
  <p class="pp said">{t('Le téléphone et la montre ne se parlent que lorsqu’ils sont côte à côte. Rien ne passe par un serveur.')}</p>
{/if}

<style>
  .first { margin-top: 14px; }
  .which, .always { cursor: default; }
  .which i, .always i { color: var(--accent-text); }
  .led { width: 9px; height: 9px; margin-right: 4px; border-radius: 50%; background: var(--accent); }
  .always > :global(.icon) { color: var(--accent-text); }
  .said { margin-top: 13px; }
</style>
