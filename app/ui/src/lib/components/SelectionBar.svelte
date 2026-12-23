<script lang="ts">
  // Actions on the rows checked in a list (meetings, projects, notes), shown while some are: "select
  // all" for the rows shown, how many are checked, Tags and Project (meetings only), Share (one archive of Khairan
  // files; not for notes), Move (notes only), Delete, and clearing (Escape too).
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
    onproject,
    onmove,
    ondelete,
    deleteLabel,
  }: {
    /** Rows checked. */
    count: number;
    /** Rows shown. */
    total: number;
    /** How many are checked, in words ("2 réunions sélectionnées"). */
    label: string;
    onall: (on: boolean) => void;
    onclear: () => void;
    /** One archive of Khairan files: the button is shown only with it. */
    onshare?: () => void;
    /** Tags of the rows checked (meetings): the button is shown only with it. */
    ontag?: () => void;
    /** Into a project (meetings, #1293): the button is shown only with it, and Share is then drawn as
     * its icon alone, so that the buttons hold on one line in the list. */
    onproject?: () => void;
    /** Into a folder or a project (notes, #1242): the button is shown only with it. */
    onmove?: () => void;
    ondelete: () => void;
    /** The delete button's text, « Supprimer… » by default. */
    deleteLabel?: string;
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
  <!-- With « Projet… » the buttons fill their line: clearing sits beside the count. -->
  {#if onproject}{@render clear()}{/if}
  <span class="acts" class:below={!!onproject}>
    {#if ontag}<button class="btn sm icon" onclick={ontag} disabled={!count} title={t('Ajouter ou retirer une étiquette sur chaque réunion sélectionnée')} aria-label={t('Étiquettes…')}><Icon name="tag" size={13} /></button>{/if}
    {#if onproject}<button class="btn sm" onclick={onproject} disabled={!count} title={t('Changer de projet…')}><Icon name="project" size={13} />{t('Projet…')}</button>{/if}
    {#if onshare}<button class="btn sm" class:icon={!!onproject} onclick={onshare} disabled={!count} title={t('Un fichier Khairan par élément, réunis dans une archive .zip')} aria-label={onproject ? t('Partager…') : undefined}><Icon name="share" size={13} />{#if !onproject}{t('Partager…')}{/if}</button>{/if}
    {#if onmove}<button class="btn sm" onclick={onmove} disabled={!count}><Icon name="folder" size={13} />{t('Déplacer…')}</button>{/if}
    <button class="btn sm danger" onclick={ondelete} disabled={!count}><Icon name="trash" size={13} />{deleteLabel ?? t('Supprimer…')}</button>
    {#if !onproject}{@render clear()}{/if}
  </span>
</div>

{#snippet clear()}
  <button class="btn ghost sm icon" onclick={onclear} title={t('Annuler la sélection (Échap)')} aria-label={t('Annuler la sélection')}><Icon name="x" size={13} /></button>
{/snippet}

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
  .acts.below { width: 100%; }
</style>
