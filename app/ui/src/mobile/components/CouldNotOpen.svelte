<script lang="ts">
  // Khairan could not open: why, a second try, and something to show to who can help.
  import { t } from '../../lib/i18n.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import { loadAgain, shareLog, startAgain } from '../native';
  import Empty from './Empty.svelte';

  let { why }: { why: string } = $props();
  /** What the last try said. */
  let still = $state('');
  let trying = $state(false);
  const reason = $derived(still || why);

  async function again() {
    if (trying) return;
    trying = true;
    // The same answer may come at once: that it was tried has to be seen.
    const seen = new Promise((done) => setTimeout(done, 500));
    try {
      await startAgain();
      // All that the page asked for while Khairan was closed has failed: it starts over too.
      loadAgain();
    } catch (e) {
      await seen;
      still = e instanceof Error ? e.message : String(e);
      trying = false;
    }
  }
  /** Back from the system's settings, where room was made, or on the screen of a phone that was locked. */
  const back = () => document.visibilityState === 'visible' && void again();
</script>

<svelte:document onvisibilitychange={back} />

<div class="closed">
  <Empty icon="notes" title={t('Khairan n’a pas pu s’ouvrir')} text={reason.charAt(0).toUpperCase() + reason.slice(1)}>
    <button type="button" class="bt pri big wide" aria-busy={trying} onclick={() => void again()}>{trying ? t('Ouverture…') : t('Réessayer')}</button>
    <button type="button" class="bt big wide" onclick={() => void shareLog().catch(toastError)}>{t('Envoyer le journal technique')}</button>
    <p class="after">{t('Rien n’a été effacé. Si cela continue, envoyez le journal technique à qui peut vous aider : il ne contient ni vos notes ni vos réunions.')}</p>
  </Empty>
</div>

<style>
  .closed { width: 100%; max-width: 400px; margin: auto; }
  .closed > :global(.none) { padding: 24px 0; }
  .bt + .bt { margin-top: 12px; }
  .after { margin: 20px 0 0; font-size: 1.45rem; line-height: 1.45; color: var(--text-2); }
</style>
