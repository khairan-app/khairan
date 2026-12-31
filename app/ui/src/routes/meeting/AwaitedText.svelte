<script lang="ts">
  // The text of a meeting that Khairan writes from its recording once it is over, as when it was stopped before the
  // transcription model was there. Shown in the place of what this text would give: the transcript, the summary.
  import { api } from '../../lib/api';
  import { sentence } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { isListening } from '../../lib/listening';
  import { live } from '../../lib/live.svelte';
  import type { RecordedHere } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';

  let { meetingId, text }: { meetingId: string; text: RecordedHere } = $props();
  const failed = $derived(text.text === 'failed');
  // Put off after a try that did not work.
  const refused = $derived(text.text === 'waiting' && !!text.error);
  let asking = $state(false);
  async function retry() {
    asking = true;
    await api.retryTranscription(meetingId).catch(toastError);
    asking = false;
  }
</script>

{#if failed || refused}
  <h3>{failed ? t('La transcription n’a pas pu être écrite') : t('La transcription n’a pas encore pu être écrite')}</h3>
  {#if text.error}<p class="why">{sentence(text.error)}</p>{/if}
  <p>{failed ? t('L’enregistrement de la réunion reste sur cet ordinateur.') : t('Khairan garde l’enregistrement de la réunion et réessaie tout seul.')}</p>
  <button class="btn primary" onclick={retry} disabled={asking}>{failed ? t('Réessayer') : t('Réessayer maintenant')}</button>
{:else if isListening(live.s)}
  <h3>{t('La transcription n’est pas encore écrite')}</h3>
  <p>{t('Khairan l’écrira à partir de l’enregistrement, une fois la réunion en cours terminée.')}</p>
{:else}
  <h3>{t('La transcription est en cours d’écriture')}</h3>
  <p>{t('Khairan l’écrit à partir de l’enregistrement de la réunion. La première fois, il télécharge d’abord son modèle de transcription, ce qui peut prendre plusieurs minutes. Vous pouvez quitter cette page : une notification vous préviendra.')}</p>
{/if}

<style>
  .why { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
