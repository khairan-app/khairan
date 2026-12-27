<script lang="ts">
  // What Khairan tells once the computer is done with what was asked of it from here.
  import { t } from '../../lib/i18n.svelte';
  import { chooseWatch, watch } from '../watch.svelte';
  import Row from './Row.svelte';

  let { wrist }: { /** With a watch, it is told there too. */ wrist: boolean } = $props();
  const now = $derived(watch.now);
</script>

{#if now}
  <Row icon="file" label={t('Compte rendu prêt')} sub={wrist ? t('Celui que vous avez demandé, ici et à votre poignet. App fermée, il peut tarder.') : t('Celui que vous avez demandé. App fermée, il peut tarder.')} checked={now.ready} onclick={() => void chooseWatch({ ready: !now.ready })} />
  <Row icon="ask" label={t('Réponse prête')} sub={wrist ? t('À une question que vous avez posée, ici et à votre poignet. Sans son.') : t('À une question que vous avez posée. Sans son.')} checked={now.answers} onclick={() => void chooseWatch({ answers: !now.answers })} />
{/if}
