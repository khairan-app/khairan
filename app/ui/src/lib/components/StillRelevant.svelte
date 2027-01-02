<script lang="ts">
  // The three answers to « Toujours d'actualité ? » (#1664): keep the action, give it a date, drop it.
  import { tick } from 'svelte';
  import { api } from '../api';
  import { focusAfterAnswer } from '../actionFocus';
  import type { Corrections } from '../corrections.svelte';
  import { t } from '../i18n.svelte';
  import type { Action } from '../types';
  import { toast, toastError } from '../ui.svelte';

  let { action, corrections, reload }: { action: Action; corrections: Corrections; reload: () => unknown } = $props();

  let root: HTMLElement | undefined = $state();
  let dating = $state(false);
  let due = $state('');
  let busy = $state(false);

  async function answer(write: () => Promise<unknown>, done: string) {
    const focus = focusAfterAnswer(root);
    busy = true;
    try {
      await write();
      await reload();
      toast(done);
      await focus();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
  const keep = () => answer(() => api.keepAction(action.id), t('Action gardée.'));
  const date = () => answer(() => api.updateAction(action.id, { due }), t('Échéance enregistrée.'));

  async function toggleDate(on: boolean) {
    dating = on;
    await tick();
    root?.querySelector<HTMLElement>(on ? 'input' : '[data-date]')?.focus();
  }
</script>

<div class="still" role="group" aria-label={t('Toujours d’actualité ? {text}', { text: action.text })} bind:this={root}>
  {#if dating}
    <form onsubmit={(e) => { e.preventDefault(); if (due) void date(); }}>
      <label>{t('Échéance')} <input class="input" type="date" bind:value={due} required onkeydown={(e) => e.key === 'Escape' && void toggleDate(false)} /></label>
      <button class="btn sm" type="submit" disabled={busy || !due}>{t('Enregistrer')}</button>
      <button class="btn ghost sm" type="button" onclick={() => toggleDate(false)}>{t('Annuler')}</button>
    </form>
  {:else}
    <button class="btn sm" type="button" disabled={busy} onclick={keep} aria-label={t('Garder « {text} »', { text: action.text })}>{t('Garder')}</button>
    <button class="btn ghost sm" type="button" data-date disabled={busy} onclick={() => toggleDate(true)} aria-label={t('Donner une date à « {text} »', { text: action.text })}>{t('Donner une date')}</button>
    <button class="btn ghost sm" type="button" disabled={busy} onclick={() => corrections.removeAction(action.id)} aria-label={t('Abandonner « {text} »', { text: action.text })}>{t('Abandonner')}</button>
  {/if}
</div>

<style>
  .still, form { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; }
  .still { margin-top: 8px; }
  label { font-size: var(--fs-meta); color: var(--text-2); display: inline-flex; align-items: center; gap: 6px; }
  .input { width: auto; height: 28px; font-size: 12.5px; }
</style>
