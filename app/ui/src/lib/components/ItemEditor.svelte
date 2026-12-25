<script lang="ts">
  // The editor of an action (text, owner, due date, removal) or of a decision (text), in the place
  // of its row (#1290). It gives back only what the user changed.
  import { onMount } from 'svelte';
  import { t } from '../i18n.svelte';
  import { shortDate } from '../format';
  import type { ItemChange } from '../corrections.svelte';

  let {
    kind,
    text,
    owner = '',
    due = null,
    owners = [],
    onsave,
    oncancel,
    onremove,
  }: {
    kind: 'action' | 'decision';
    text: string;
    /** The owner as the row shows it (a speaker's name, not its label). */
    owner?: string;
    due?: string | null;
    /** Names offered for the owner. */
    owners?: string[];
    onsave: (change: ItemChange) => Promise<void>;
    oncancel: () => void;
    onremove?: () => Promise<void>;
  } = $props();

  const uid = $props.id();
  const isDate = (d: string | null) => !!d && /^\d{4}-\d{2}-\d{2}$/.test(d);
  // The values the editor opened with: a reload of the list meanwhile does not replace the draft.
  // svelte-ignore state_referenced_locally
  const start = { text, owner, due: isDate(due) ? (due as string) : '' };
  // A due date written in words by the summary: no date field can show it.
  // svelte-ignore state_referenced_locally
  const words = due && !isDate(due) ? due : '';
  let draft = $state({ ...start });
  let dropDue = $state(false);
  let busy = $state(false);
  let field: HTMLTextAreaElement | undefined = $state();

  onMount(() => field?.focus());

  async function run(what: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await what();
    } finally {
      busy = false;
    }
  }

  function save(e?: Event) {
    e?.preventDefault();
    if (!draft.text.trim()) return;
    const change: ItemChange = {};
    if (draft.text.trim() !== start.text) change.text = draft.text.trim();
    if (kind === 'action') {
      if (draft.owner.trim() !== start.owner) change.owner = draft.owner.trim();
      if (draft.due !== start.due) change.due = draft.due;
      else if (dropDue) change.due = '';
    }
    void run(() => onsave(change));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      // Not the panel or dialog behind.
      e.preventDefault();
      e.stopPropagation();
      oncancel();
    } else if (e.key === 'Enter' && !e.shiftKey && e.target === field) {
      save(e);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form class="item-editor" onsubmit={save} {onkeydown} aria-label={kind === 'action' ? t('Corriger l’action') : t('Corriger la décision')}>
  <label class="wide" for="{uid}-text">{kind === 'action' ? t('Action') : t('Décision')}</label>
  <textarea id="{uid}-text" class="input wide" rows="2" maxlength="5000" bind:value={draft.text} bind:this={field}></textarea>
  {#if kind === 'action'}
    <div class="ie-field">
      <label for="{uid}-owner">{t('Responsable')}</label>
      <input id="{uid}-owner" class="input" maxlength="200" list="{uid}-owners" bind:value={draft.owner} />
      <datalist id="{uid}-owners">{#each owners as o (o)}<option value={o}></option>{/each}</datalist>
    </div>
    <div class="ie-field">
      <label for="{uid}-due">{t('Échéance')}</label>
      <input id="{uid}-due" class="input" type="date" bind:value={draft.due} />
    </div>
    {#if words}
      <label class="wide words small">
        <input class="tick" type="checkbox" bind:checked={dropDue} />
        <span>{t('Retirer l’échéance « {due} »', { due: isDate(words) ? shortDate(words) : words })}</span>
      </label>
    {/if}
  {/if}
  <div class="wide buttons">
    {#if onremove}
      <button class="btn sm ghost remove" type="button" disabled={busy} onclick={() => run(onremove)}>{t('Supprimer l’action')}</button>
    {/if}
    <span class="grow"></span>
    <button class="btn sm" type="button" disabled={busy} onclick={oncancel}>{t('Annuler')}</button>
    <button class="btn sm primary" type="submit" disabled={busy || !draft.text.trim()}>{t('Enregistrer')}</button>
  </div>
</form>

<style>
  .item-editor { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 6px 10px; flex: 1; min-width: 0; width: 100%; text-align: left; }
  .wide { grid-column: 1 / -1; }
  label { font-size: var(--fs-meta); color: var(--text-2); }
  textarea { width: 100%; resize: vertical; min-height: 52px; padding-top: 7px; padding-bottom: 7px; line-height: 1.45; }
  .ie-field { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .ie-field .input { width: 100%; }
  .words { display: flex; align-items: center; gap: 8px; }
  .buttons { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-top: 4px; }
  .remove { color: var(--warn-text); }
  .grow { flex: 1; }
</style>
