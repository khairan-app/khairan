<script lang="ts">
  // Where a question is written. What is typed and not asked stays, wherever the user goes.
  import { t } from '../../lib/i18n.svelte';
  import { fit } from '../fit';
  import { toField } from '../focus';
  import { ask, draftOf, LONGEST, setDraft } from '../questions.svelte';
  import Ico from './Ico.svelte';

  let { meeting, placeholder, onasked = () => {} }: { meeting: string; placeholder: string; onasked?: () => void } = $props();
  const text = $derived(draftOf(meeting));
  let field: HTMLTextAreaElement | undefined = $state();

  async function send() {
    const asked = text;
    if (!(await ask(meeting, asked))) return;
    if (draftOf(meeting) === asked) setDraft(meeting, '');
    // The keyboard goes, and what it hid is back: the question, and soon its answer.
    field?.blur();
    onasked();
  }
  function key(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.shiftKey || e.isComposing) return;
    e.preventDefault();
    if (text.trim()) void send();
    else field?.blur();
  }
</script>

<form class="ask" onsubmit={(e) => { e.preventDefault(); void send(); }}>
  <div class="in" use:toField><Ico name="ask" size={21} stroke={1.8} /><textarea bind:this={field} class="inp" rows="1" maxlength={LONGEST} bind:value={() => text, (now) => setDraft(meeting, now)} use:fit={text || placeholder} {placeholder} enterkeyhint="send" onkeydown={key}></textarea></div>
  <button type="submit" class="send tap" disabled={!text.trim()} aria-label={t('Envoyer la question')}><Ico name="up" size={20} stroke={2} /></button>
</form>

<style>
  /* The words are touched from edge to edge, not only where they are written. */
  .ask { display: flex; align-items: end; gap: 8px; padding-right: 6px; border: 1px solid var(--field-border); border-radius: 27px; background: var(--surface); font-size: 1.65rem; }
  .ask:focus-within { border-color: transparent; box-shadow: 0 0 0 1.5px var(--accent), 0 0 0 5px var(--accent-soft-2); }
  .in { display: flex; flex: 1; align-items: start; gap: 11px; min-width: 0; padding: calc((52px - 1.4em) / 2) 0 calc((52px - 1.4em) / 2) 17px; }
  .in > :global(.icon) { flex: none; margin-top: calc((1.4em - 21px) / 2); color: var(--accent-text); }
  .inp { display: block; max-height: 26vh; resize: none; line-height: 1.4; }
  .send { display: grid; flex: none; place-items: center; width: 42px; height: 42px; margin: 5px 0; border-radius: 50%; background: linear-gradient(180deg, var(--start-1), var(--start-2)) !important; color: #fff !important; }
  .send:disabled { background: var(--surface-3) !important; color: var(--text-2) !important; opacity: 1 !important; }
</style>
