<script lang="ts">
  // What is done to a sentence of the transcript (#1447): corrected, given its first text back, copied
  // or removed. The correction is typed in the same sheet.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Segment } from '../../lib/types';
  import { copyText, toast, toastError } from '../../lib/ui.svelte';
  import { fit } from '../fit';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let {
    sentence,
    fixed = false,
    onchange,
    onremove,
    onclose,
  }: {
    sentence: Segment;
    /** While the meeting is listened to, its text is not corrected. */
    fixed?: boolean;
    onchange: (next: Segment) => void;
    onremove: () => void;
    onclose: () => void;
  } = $props();

  let writing = $state(false);
  let text = $state('');
  let saving = false;
  const focus = (el: HTMLTextAreaElement) => el.focus();

  function correct() {
    text = sentence.text;
    writing = true;
  }

  /** `null`: the text it was transcribed with. */
  async function write(next: string | null) {
    if (saving) return;
    if (next !== null && !next) return void toastError(t('La phrase est vide : supprimez-la plutôt.'));
    if (next === sentence.text) return onclose();
    saving = true;
    try {
      onchange(await api.editSegment(sentence.id, next));
      onclose();
    } catch (e) {
      // The sheet stays, with what was typed.
      toastError(e);
    } finally {
      saving = false;
    }
  }

  async function copy() {
    const copied = await copyText(sentence.text);
    onclose();
    if (copied) toast(t('Phrase copiée.'), 'ok');
    else toastError(t('Copie impossible.'));
  }
</script>

<Sheet title={writing ? t('Corriger la phrase') : t('Phrase')} {onclose} closeButton>
  {#if writing}
    <form onsubmit={(e) => { e.preventDefault(); void write(text.trim()); }}>
      <span class="boxed"><textarea class="inp" rows="2" bind:value={text} use:fit={text} use:focus aria-label={t('Texte de la phrase')}></textarea></span>
      <button type="submit" class="bt big wide pri">{t('Enregistrer')}</button>
    </form>
  {:else}
    <p class="pp quote">{sentence.text}</p>
    <div class="cd">
      {#if !fixed}
        <Row icon="pencil" label={t('Corriger')} onclick={correct} />
        {#if sentence.original_text !== null}<Row icon="undo" label={t('Rétablir le texte transcrit')} sub={sentence.original_text} onclick={() => void write(null)} />{/if}
      {/if}
      <Row icon="copy" label={t('Copier')} onclick={() => void copy()} />
    </div>
    <div class="cd">
      <Row icon="trash" label={t('Supprimer la phrase')} danger onclick={() => { onremove(); onclose(); }} />
    </div>
  {/if}
</Sheet>

<style>
  .quote { display: -webkit-box; margin: 0 0 12px; overflow: hidden; overflow-wrap: anywhere; -webkit-line-clamp: 4; line-clamp: 4; -webkit-box-orient: vertical; }
  .cd + .cd { margin-top: 13px; }
</style>
