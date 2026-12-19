<script lang="ts">
  // Actions on the rows checked in a list (meetings, projects), shown while some are: "select
  // all" for the rows shown, how many are checked, Tags (meetings only), Share (one archive of Khairan
  // files), Delete, and clearing (Escape too).
  import Icon from './Icon.svelte';
  import { t } from '../i18n.svelte';

  let {
    count,
    total,
    label,
    onall,
    onclear,
    onshare,
    ontag,
    ondelete,
  }: {
    /** Rows checked. */
    count: number;
    /** Rows shown. */
    total: number;
    /** How many are checked, in words ("2 réunions sélectionnées"). */
    label: string;
    onall: (on: boolean) => void;
    onclear: () => void;
    onshare: () => void;
    /** Tags of the rows checked (meetings): the button is shown only with it. */
    ontag?: () => void;
    ondelete: () => void;
  } = $props();

  let box: HTMLInputElement | undefined = $state();
  $effect(() => {
    if (box) box.indeterminate = count > 0 && count < total;
  });
</script>

<div class="selbar" role="toolbar" aria-label={t('Actions sur la sélection')}>
  <input
    bind:this={box}
    type="checkbox"
    checked={total > 0 && count >= total}
    onchange={(e) => onall(e.currentTarget.checked)}
    aria-label={t('Tout sélectionner')}
    title={t('Tout sélectionner')}
  />
  <span class="count grow" aria-live="polite">{label}</span>
  <span class="acts">
    {#if ontag}<button class="btn sm icon" onclick={ontag} title={t('Ajouter ou retirer une étiquette sur chaque réunion sélectionnée')} aria-label={t('Étiquettes…')}><Icon name="tag" size={13} /></button>{/if}
    <button class="btn sm" onclick={onshare} title={t('Un fichier Khairan par élément, réunis dans une archive .zip')}><Icon name="share" size={13} />{t('Partager…')}</button>
    <button class="btn sm danger" onclick={ondelete}><Icon name="trash" size={13} />{t('Supprimer…')}</button>
    <button class="btn ghost sm icon" onclick={onclear} title={t('Annuler la sélection (Échap)')} aria-label={t('Annuler la sélection')}><Icon name="x" size={13} /></button>
  </span>
</div>

<style>
  .selbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0 10px 8px;
    padding: 6px 6px 6px 12px;
    border-radius: 10px;
    background: var(--accent-soft);
    border: 1px solid var(--accent-line);
    animation: appear var(--t) var(--ease);
  }
  .count { margin-left: 4px; white-space: nowrap; font-size: var(--fs-meta); font-weight: 600; color: var(--accent-text); }
  /* In a narrow list the buttons go to a second line together rather than under the next pane. */
  .acts { display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: center; gap: 6px; margin-left: auto; }
</style>
