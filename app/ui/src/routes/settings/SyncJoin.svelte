<script lang="ts">
  // Links this computer to the one whose code is pasted here. The core answers once the other computer
  // accepted; the first exchange then goes on by itself (`progress`). What it refuses is said under
  // the field. Through the online space, in `dir`, the other computer takes a moment to answer.
  import { onDestroy, onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { putDeviceSync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { toast, toastError } from '../../lib/ui.svelte';

  let { linked, dir = null, onclose }: {
    /** This computer is already linked to other devices: it will leave them. */
    linked: boolean;
    /** The folder of the online space the other computer uses, on this one. */
    dir?: string | null;
    onclose: () => void;
  } = $props();

  let code = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let field: HTMLInputElement | undefined = $state();
  onMount(() => field?.focus());
  let left = false;
  onDestroy(() => (left = true));

  async function join(e: SubmitEvent) {
    e.preventDefault();
    // A message can cut the code into lines.
    const pasted = code.replace(/\s+/g, '');
    if (!pasted || busy) return;
    busy = true;
    error = null;
    try {
      putDeviceSync(await api.deviceSyncJoin(pasted, dir ?? undefined));
      toast(t('Cet ordinateur est relié. Vos notes et vos réunions arrivent.'));
      onclose();
    } catch (err) {
      // The page was left meanwhile: there is no field any more to say it under.
      if (left) toastError(err);
      error = err instanceof Error ? err.message : String(err);
      // Selected, so that a new code pasted replaces it.
      field?.select();
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={join} aria-labelledby="sync-join-title" data-sync-join>
  <h3 id="sync-join-title">{t('Relier cet ordinateur à un autre')}</h3>
  <p>{t('Sur l’autre ordinateur, ouvrez Réglages › Synchronisation, choisissez « Relier un autre ordinateur » et copiez le code.')}</p>
  <div class="field-col">
    <label for="sync-join-code">{t('Code de l’autre ordinateur')}</label>
    <input
      id="sync-join-code"
      class="input"
      bind:this={field}
      bind:value={code}
      oninput={() => (error = null)}
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      aria-invalid={error !== null}
      aria-describedby="{error !== null ? 'sync-join-error ' : ''}sync-join-warning"
    />
    {#if error !== null}<p class="err" id="sync-join-error" role="alert">{error}</p>{/if}
  </div>
  <p class="warning" id="sync-join-warning">
    {t('Les notes, projets et réunions des deux ordinateurs seront réunis. Rien n’est effacé.')}
    {#if linked}{t('Cet ordinateur quittera les appareils auxquels il est déjà relié.')}{/if}
  </p>
  {#if busy && dir}<p role="status">{t('L’autre ordinateur répond par votre espace en ligne : cela peut prendre une minute ou deux. Laissez sa page ouverte.')}</p>{/if}
  <div class="row wrap">
    <button type="submit" class="btn primary" disabled={!code.trim()} aria-disabled={busy}>{busy ? t('Connexion…') : t('Relier')}</button>
    <button type="button" class="btn" disabled={busy} onclick={onclose}>{t('Annuler')}</button>
  </div>
</form>

<style>
  form { display: flex; flex-direction: column; gap: 12px; padding-top: 14px; border-top: 1px solid var(--line); line-height: 1.5; }
  h3 { font-size: var(--fs-body); font-weight: 600; }
  .field-col { display: flex; flex-direction: column; gap: 5px; }
  label { font-size: var(--fs-ui); font-weight: 500; }
  .input { font-family: var(--mono); font-size: 12px; }
  .err { font-size: var(--fs-ui); color: var(--err-text); overflow-wrap: anywhere; }
  .btn[aria-disabled='true'] { opacity: 0.6; }
</style>
