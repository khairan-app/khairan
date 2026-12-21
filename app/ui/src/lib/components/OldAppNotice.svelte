<script lang="ts">
  // macOS: Sténo 1.x's app, which Khairan replaces (D-015), is still installed. Offers to move it to
  // the Trash, on the user's click only and never while it runs: Khairan never quits it (it may be
  // recording a meeting), it asks to quit it first. « Plus tard » hides it until Khairan restarts,
  // « Ne plus demander » for good (both kept by the core, `dismiss_old_app`). The core answers
  // null on Linux and Windows: nothing is shown there.
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { OldApp } from '../types';
  import { t } from '../i18n.svelte';
  import { toast, toastError } from '../ui.svelte';
  import Icon from './Icon.svelte';

  /** `onclosed`: the notice went away after one of its buttons (the focus can go elsewhere). */
  let { onclosed }: { onclosed?: () => void } = $props();

  let app = $state<OldApp | null>(null);
  let busy = $state(false);
  /** Checked again (or asked to move it) while it still runs: said in the notice. */
  let stillRunning = $state(false);

  onMount(() => {
    api
      .oldAppStatus()
      .then((s) => (app = s))
      .catch(() => {});
  });

  function close() {
    app = null;
    onclosed?.();
  }

  /** What is left to offer after an action: another copy, the same one still running, or none. */
  function follow(left: OldApp | null, wasRunning: boolean) {
    if (!left) return close();
    stillRunning = left.running && wasRunning;
    app = left;
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }

  const trash = () =>
    run(async () => {
      const wasRunning = !!app?.running;
      const left = await api.trashOldApp();
      if (!left || left.path !== app?.path) toast(t('Sténo est dans la corbeille : vous pouvez l’y récupérer si besoin.'), 'ok');
      // Found running at the last moment: the notice now says to quit it first.
      follow(left, wasRunning || !!left?.running);
    });

  const check = () =>
    run(async () => {
      follow(await api.oldAppStatus(), true);
    });

  const dismiss = (forever: boolean) =>
    run(async () => {
      await api.dismissOldApp(forever);
      close();
    });
</script>

{#if app}
  <section class="old-app" aria-labelledby="old-app-h" data-old-app>
    <Icon name={app.running ? 'warn' : 'info'} size={16} />
    <div class="grow">
      <h2 id="old-app-h">{t('Sténo est encore installé')}</h2>
      <p>{t('Khairan remplace Sténo. Vos réunions, vos notes et vos réglages sont déjà dans Khairan : rien n’est supprimé, et Sténo pourra être récupéré dans la corbeille.')}</p>
      <p class="path small faint">{app.path}</p>
      <p role="status" class:running={app.running}>
        {#if app.running}{stillRunning
            ? t('Sténo est toujours ouvert. Quittez-le depuis son icône de la barre des menus, puis vérifiez à nouveau.')
            : t('Sténo est ouvert : quittez-le d’abord, puis vérifiez à nouveau. Khairan ne le quitte jamais à votre place, car il enregistre peut-être une réunion.')}{/if}
      </p>
      <div class="actions">
        {#if app.running}
          <button class="btn sm primary" onclick={check} disabled={busy}>{t('Vérifier à nouveau')}</button>
        {:else}
          <button class="btn sm primary" onclick={trash} disabled={busy}><Icon name="trash" size={13} />{t('Mettre Sténo à la corbeille')}</button>
        {/if}
        <button class="btn sm" onclick={() => dismiss(false)} disabled={busy}>{t('Plus tard')}</button>
        <button class="btn sm ghost" onclick={() => dismiss(true)} disabled={busy}>{t('Ne plus demander')}</button>
      </div>
    </div>
  </section>
{/if}

<style>
  .old-app { display: flex; gap: 10px; align-items: flex-start; margin: 0 0 14px; padding: 12px 14px; border-radius: 10px; background: var(--accent-soft); color: var(--accent-text); }
  .old-app > :global(.icon) { margin-top: 2px; flex: none; }
  h2 { margin: 0 0 4px; font-size: var(--fs-ui); font-weight: 600; color: var(--text); }
  p { margin: 0; color: var(--text); font-size: var(--fs-ui); line-height: 1.5; }
  p.path { margin-top: 2px; color: var(--text-2); overflow-wrap: anywhere; }
  p.running { margin-top: 6px; font-weight: 600; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
</style>
