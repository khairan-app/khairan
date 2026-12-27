<script module lang="ts">
  // One line at a time, also when the sheet is closed and opened again meanwhile.
  let sending = $state(false);
</script>

<script lang="ts">
  // A line for the note of the day. What is typed is the draft of the computer's field (`homeDraft`): it is there again when the
  // sheet is closed and opened again, and a refused line goes back to it (`sendDayLine`).
  import { onMount } from 'svelte';
  import { sendDayLine } from '../../lib/dayNote.svelte';
  import { clearHomeDraft, homeDraft, homeDraftTyped } from '../../lib/homeDraft.svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { DayNote } from '../../lib/types';
  import { fit } from '../fit';
  import Sheet from './Sheet.svelte';

  let { onadded, onclose }: { onadded: (note: DayNote) => void; onclose: () => void } = $props();

  async function send(e: SubmitEvent) {
    e.preventDefault();
    const text = homeDraft.text.trim();
    if (!text || sending) return;
    sending = true;
    clearHomeDraft();
    const note = await sendDayLine(text);
    sending = false;
    if (!note) return;
    onadded(note);
    onclose();
  }
  let field: HTMLTextAreaElement | undefined = $state();
  // The keyboard comes with the focus, the cursor after what is already there. Here rather than on the field: the sheet moves it
  // to the layers once it is made, which would take the focus away.
  onMount(() => {
    field?.focus();
    field?.setSelectionRange(field.value.length, field.value.length);
  });
</script>

<Sheet title={t('Ajouter une ligne')} {onclose} closeButton>
  <form onsubmit={send}>
    <span class="boxed"><textarea bind:this={field} class="inp" rows="3" bind:value={homeDraft.text} oninput={homeDraftTyped} aria-label={t('Ligne')} autocomplete="off" use:fit={homeDraft.text}></textarea></span>
    <button type="submit" class="bt big wide pri" disabled={sending || !homeDraft.text.trim()}>{t('Ajouter')}</button>
  </form>
</Sheet>

<style>
  .inp { display: block; resize: none; line-height: 1.4; max-height: 30vh; }
</style>
