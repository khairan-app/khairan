<script lang="ts">
  // A meeting of another device that has no summary: it can be asked for from here once a computer is linked.
  import { t } from '../../lib/i18n.svelte';
  import type { Meeting } from '../../lib/types';
  import { summaryAsked } from '../summaryAsked.svelte';
  import { sync } from '../sync.svelte';
  import Ico from './Ico.svelte';

  let { meeting: m }: { meeting: Meeting } = $props();
  const asked = summaryAsked(() => m.id);
</script>

<div class="inf" class:warn={asked.state === 'failed'}>
  <Ico name={asked.state === 'failed' ? 'warn' : 'info'} size={19} />
  <div>
    {#if asked.words}
      <p><b>{asked.words.title}</b></p>
      <p>{asked.words.text}</p>
    {:else if sync.computer}
      <p><b>{t('Pas encore de compte rendu')}</b></p>
      <p>{t('Avec l’IA choisie sur l’ordinateur, à votre demande.')}</p>
    {:else}{t('Pas encore de compte rendu. Il est rédigé par l’agent IA de votre ordinateur.')}{/if}
    {#if sync.computer && (!asked.state || asked.state === 'failed')}
      <button type="button" class="bt sm tap" disabled={asked.asking} onclick={() => void asked.ask()}>
        {#if asked.state}{t('Redemander')}{:else}<Ico name="ask" size={18} stroke={1.8} />{t('Générer dès que possible')}{/if}
      </button>
    {/if}
  </div>
</div>

<style>
  b { font-weight: 600; }
  .warn { background: var(--warn-soft); }
  .warn > :global(.icon) { color: var(--warn-text); }
  button { margin-top: 10px; }
</style>
