<script lang="ts">
  // The text of a meeting that Khairan writes from its recording once it is over, as when it was stopped before the
  // transcription model was there. Shown in the place of what this text would give, the transcript or the summary, or above it
  // when a part of the text is there already (`partial`).
  import { api } from '../../lib/api';
  import Icon from '../../lib/components/Icon.svelte';
  import { sentence } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { isListening } from '../../lib/listening';
  import { live } from '../../lib/live.svelte';
  import type { RecordedHere } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';

  // `told`: a screen reader says what changes. Only one of the two places of the page does it.
  let { meetingId, text, partial = false, told = false }: { meetingId: string; text: RecordedHere; partial?: boolean; told?: boolean } = $props();
  const failed = $derived(text.text === 'failed');
  // Put off after a try that did not work.
  const refused = $derived(text.text === 'waiting' && !!text.error);
  const listening = $derived(isListening(live.s));
  const title = $derived.by(() => {
    if (failed) return partial ? t('Une partie de la transcription n’a pas pu être écrite') : t('La transcription n’a pas pu être écrite');
    if (refused) return partial ? t('Une partie de la transcription n’a pas encore pu être écrite') : t('La transcription n’a pas encore pu être écrite');
    if (listening) return partial ? t('Une partie de la transcription n’est pas encore écrite') : t('La transcription n’est pas encore écrite');
    return partial ? t('Une partie de la transcription est en cours d’écriture') : t('La transcription est en cours d’écriture');
  });
  const next = $derived.by(() => {
    if (failed) return t('L’enregistrement de la réunion reste sur cet ordinateur.');
    if (refused) return t('Khairan garde l’enregistrement de la réunion et réessaie tout seul.');
    if (listening) return t('Khairan l’écrira à partir de l’enregistrement, une fois la réunion en cours terminée.');
    return partial
      ? t('Khairan l’écrit à partir de l’enregistrement de la réunion. Vous pouvez quitter cette page : une notification vous préviendra.')
      : t('Khairan l’écrit à partir de l’enregistrement de la réunion. La première fois, il télécharge d’abord son modèle de transcription, ce qui peut prendre plusieurs minutes. Vous pouvez quitter cette page : une notification vous préviendra.');
  });
  let asking = $state(false);
  async function retry() {
    asking = true;
    await api.retryTranscription(meetingId).catch(toastError);
    asking = false;
  }
</script>

{#snippet said()}
  {#if partial}<p><strong>{title}</strong></p>{:else}<h3>{title}</h3>{/if}
  {#if (failed || refused) && text.error}<p class="why">{sentence(text.error)}</p>{/if}
  <p>{next}</p>
{/snippet}
{#snippet again()}
  {#if failed || refused}
    <button class="btn {partial ? 'sm' : 'primary'}" onclick={retry} disabled={asking}>{failed ? t('Réessayer') : t('Réessayer maintenant')}</button>
  {/if}
{/snippet}

{#if partial}
  <div class="notice row small" class:failed class:refused>
    <Icon name={failed || refused ? 'warn' : 'wave'} size={15} />
    <div class="grow" role={told ? 'status' : undefined}>{@render said()}</div>
    {@render again()}
  </div>
{:else}
  <div class="said" role={told ? 'status' : undefined}>{@render said()}</div>
  {@render again()}
{/if}

<style>
  .why { white-space: pre-wrap; overflow-wrap: anywhere; }
  .said { display: flex; flex-direction: column; align-items: center; gap: 8px; }
  .notice { flex-wrap: wrap; align-items: center; gap: 8px; margin: 0 0 18px; padding: 10px 12px; border-radius: var(--radius); background: var(--accent-soft); color: var(--accent-text); }
  .notice.refused { background: var(--warn-soft); color: var(--warn-text); }
  .notice.failed { background: var(--err-soft); color: var(--err-text); }
  .notice .grow { min-width: 0; }
  .notice p { margin: 0; color: var(--text); }
</style>
