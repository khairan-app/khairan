<script lang="ts">
  // Find and replace bar inside a note (#1174): accessible labels, keyboard navigation (Enter /
  // Shift+Enter / Escape), match count, case sensitivity, Replace and Replace all.
  import { tick } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let {
    query = $bindable(''),
    replacement = $bindable(''),
    matchCase = $bindable(false),
    showReplace = $bindable(false),
    total = 0,
    more = false,
    active = -1,
    onQueryInput,
    onMatchCaseChange,
    onPrev,
    onNext,
    onReplaceOne,
    onReplaceAll,
    onClose,
  }: {
    query: string;
    replacement: string;
    matchCase: boolean;
    showReplace: boolean;
    total: number;
    /** The note holds more matches than `total` (the counter stopped there). */
    more?: boolean;
    active: number;
    onQueryInput: () => void;
    onMatchCaseChange: () => void;
    onPrev: () => void;
    onNext: () => void;
    onReplaceOne: () => void;
    onReplaceAll: () => void;
    onClose: () => void;
  } = $props();

  let findInput: HTMLInputElement | undefined = $state();

  export async function focusFind(selectAll = true): Promise<void> {
    await tick();
    findInput?.focus();
    if (selectAll) findInput?.select();
  }

  function onFindKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (e.shiftKey) onPrev();
      else onNext();
    }
  }

  function onReplaceKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      onReplaceOne();
    }
  }

  function toggleCase() {
    matchCase = !matchCase;
    onMatchCaseChange();
  }

  const countLabel = $derived(
    !query
      ? ''
      : total === 0
        ? t('0 résultat')
        : `${Math.max(1, active + 1)}/${total}${more ? '+' : ''}`,
  );
</script>

<div class="findbar" role="search" aria-label={t('Rechercher dans la note')} data-note-find-bar>
  <div class="frow">
    <button
      type="button"
      class="ficon"
      aria-label={showReplace ? t('Masquer le remplacement') : t('Afficher le remplacement')}
      aria-expanded={showReplace}
      title={t('Remplacer')}
      data-note-replace-toggle
      onclick={() => (showReplace = !showReplace)}
    >
      <span aria-hidden="true">{showReplace ? '▾' : '▸'}</span>
    </button>
    <input
      bind:this={findInput}
      type="search"
      class="finput grow"
      bind:value={query}
      oninput={onQueryInput}
      onkeydown={onFindKeydown}
      placeholder={t('Rechercher dans la note…')}
      aria-label={t('Rechercher dans la note')}
      data-note-find-input
    />
    <span class="fcount tnum" role="status" aria-live="polite" data-note-find-count>{countLabel}</span>
    <button
      type="button"
      class="ficon case"
      class:active={matchCase}
      aria-pressed={matchCase}
      aria-label={t('Respecter la casse')}
      title={t('Respecter la casse')}
      data-note-find-case
      onclick={toggleCase}
    >Aa</button>
    <button
      type="button"
      class="ficon"
      disabled={total === 0}
      aria-label={t('Occurrence précédente')}
      title={t('Occurrence précédente')}
      data-note-find-prev
      onclick={onPrev}
    ><span aria-hidden="true">↑</span></button>
    <button
      type="button"
      class="ficon"
      disabled={total === 0}
      aria-label={t('Occurrence suivante')}
      title={t('Occurrence suivante')}
      data-note-find-next
      onclick={onNext}
    ><span aria-hidden="true">↓</span></button>
    <button
      type="button"
      class="ficon"
      aria-label={t('Fermer la recherche')}
      title={t('Fermer la recherche')}
      data-note-find-close
      onclick={onClose}
    ><Icon name="x" size={13} /></button>
  </div>
  {#if showReplace}
    <div class="frow rrow">
      <input
        type="text"
        class="finput grow"
        bind:value={replacement}
        onkeydown={onReplaceKeydown}
        placeholder={t('Remplacer par…')}
        aria-label={t('Remplacer par')}
        data-note-replace-input
      />
      <button
        type="button"
        class="btn sm"
        disabled={total === 0}
        data-note-replace-one
        onclick={onReplaceOne}
      >{t('Remplacer')}</button>
      <button
        type="button"
        class="btn sm"
        disabled={total === 0}
        data-note-replace-all
        onclick={onReplaceAll}
      >{t('Tout remplacer')}</button>
    </div>
  {/if}
</div>

<style>
  .findbar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 24px;
    border-bottom: 1px solid var(--line);
    background: var(--surface-2);
    font-size: var(--fs-meta);
  }
  .frow { display: flex; align-items: center; gap: 4px; }
  .rrow { padding-left: 28px; }
  .finput {
    min-width: 140px;
    max-width: 340px;
    height: 26px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }
  .finput:focus-visible { outline: 2px solid var(--focus); outline-offset: -1px; }
  .fcount {
    min-width: 56px;
    text-align: right;
    color: var(--text-2);
    font-size: var(--fs-micro);
    padding: 0 4px;
  }
  .ficon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 26px;
    height: 26px;
    padding: 0 5px;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--fs-meta);
    cursor: pointer;
  }
  .ficon:hover:not(:disabled) { background: var(--hover); color: var(--text); }
  .ficon:disabled { opacity: 0.4; cursor: default; }
  .ficon.active {
    background: var(--accent-soft-2);
    border-color: var(--accent-line);
    color: var(--accent-text);
    font-weight: 600;
  }
  .case { font-size: var(--fs-micro); font-weight: 600; }
</style>
