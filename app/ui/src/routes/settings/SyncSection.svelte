<script lang="ts">
  // Settings › « Synchronisation »: the three ways the notes and the meetings can reach the user's other
  // devices (directly, through their online space, through a folder on disk), several at once if they
  // like, none by default. Above them, what waits for the user: a sync that stopped, deletions made
  // elsewhere, the first exchange under way.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { heldLabel, progressLabel } from '../../lib/deviceSync';
  import { applySync, deviceSync, loadDeviceSync, useDeviceSync } from '../../lib/deviceSync.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { confirmDialog, refocusList, toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import NotesSyncSection from './NotesSyncSection.svelte';
  import SyncDirect from './SyncDirect.svelte';
  import SyncHeldList from './SyncHeldList.svelte';
  import SyncJoin from './SyncJoin.svelte';
  import SyncSpace from './SyncSpace.svelte';

  onMount(() => useDeviceSync());

  const status = $derived(deviceSync.status);
  /** Something ties this computer to others, whichever way is on. */
  const linked = $derived(!!status && (status.devices.length > 0 || status.space !== null || status.paused !== null));
  const canSync = $derived(!!status && !status.paused && status.devices.length > 0 && (status.direct.on || status.space !== null));

  let root: HTMLElement | undefined = $state();
  /** What was focused went away with the question or the group: back to the first control. */
  const refocus = () => refocusList(root, 'input, button', 0);

  let relinking = $state(false);
  async function relinked() {
    relinking = false;
    await refocus();
  }

  let answering = false;
  async function answer(remove: boolean) {
    if (answering) return;
    answering = true;
    const sure = !remove || (await confirmDialog({
      title: t('Supprimer ici aussi ?'),
      message: t('Ce qui a été effacé pour de bon ne pourra pas être récupéré.'),
      confirm: t('Supprimer ici aussi'),
      danger: true,
    }));
    const ok = sure && (await applySync(() => api.deviceSyncAnswerDeletions(remove)));
    answering = false;
    if (!ok) return;
    toast(remove ? t('Supprimé ici aussi.') : t('Tout est gardé, et reviendra sur vos autres appareils.'));
    await refocus();
  }

  async function syncNow() {
    try {
      await api.deviceSyncNow();
      toast(t('Synchronisation lancée.'));
    } catch (e) {
      toastError(e);
    }
  }

  async function leave() {
    const ok = await confirmDialog({
      title: t('Ne plus synchroniser cet ordinateur ?'),
      message: t('Les données restent sur cet ordinateur et sur les autres. Elles ne seront plus échangées.'),
      confirm: t('Ne plus synchroniser'),
      danger: true,
    });
    if (!ok || !(await applySync(() => api.deviceSyncLeave()))) return;
    toast(t('Cet ordinateur n’est plus synchronisé.'));
    await refocus();
  }
</script>

<div class="sync" bind:this={root}>
  <p class="intro muted">{t('Khairan fonctionne sans rien synchroniser. Pour retrouver vos notes et vos réunions sur un autre appareil, choisissez par où elles passent. Vous pouvez en activer plusieurs.')}</p>
  <p class="never"><Icon name="shield" size={14} />{t('Rien ne passe par un serveur de Khairan. L’audio et ce qui est confidentiel ne partent jamais.')}</p>

  {#if !status && deviceSync.loaded}
    <div class="notice err" role="status" data-sync-notice="unavailable">
      <Icon name="warn" size={16} />
      <div class="grow col">
        <p>{t('Khairan n’a pas pu lire l’état de la synchronisation.')}</p>
        <div class="row"><button type="button" class="btn sm" onclick={() => loadDeviceSync()}>{t('Réessayer')}</button></div>
      </div>
    </div>
  {/if}

  {#if status?.paused}
    <div class="notice warn" data-sync-notice={status.paused}>
      <Icon name="warn" size={16} />
      <div class="grow col">
        <div role="status">
          {#if status.paused === 'copied'}
            <p><strong>{t('Ces données viennent d’un autre ordinateur.')}</strong></p>
            <p>{t('La synchronisation s’est arrêtée pour ne pas confondre les deux. Rien n’est perdu : reliez à nouveau cet ordinateur pour la reprendre.')}</p>
          {:else}
            <p><strong>{t('Cet ordinateur a été retiré du groupe depuis un autre appareil.')}</strong></p>
            <p>{t('Vos notes et vos réunions restent ici, mais elles ne sont plus échangées.')}</p>
          {/if}
        </div>
        {#if relinking}
          <SyncJoin linked={false} dir={status.space?.dir} onclose={relinked} />
        {:else}
          <div class="row"><button type="button" class="btn sm" onclick={() => (relinking = true)}>{t('Relier à nouveau')}</button></div>
        {/if}
      </div>
    </div>
  {/if}

  {#if status?.held}
    <div class="notice warn" data-sync-notice="held">
      <Icon name="warn" size={16} />
      <div class="grow col">
        <div role="status">
          <p><strong>{heldLabel(status.held)}</strong></p>
          <p>{t('Rien n’est supprimé ici sans votre accord. « Tout garder » remet aussi tout sur vos autres appareils.')}</p>
        </div>
        <SyncHeldList held={status.held} />
        <div class="row wrap">
          <button type="button" class="btn sm danger" onclick={() => answer(true)}>{t('Supprimer ici aussi')}</button>
          <button type="button" class="btn sm" onclick={() => answer(false)}>{t('Tout garder')}</button>
        </div>
      </div>
    </div>
  {/if}

  {#if status?.progress}
    {@const p = status.progress}
    <div class="notice" data-sync-notice="progress">
      <div class="grow col">
        <div class="row"><p class="grow"><strong>{t('Première synchronisation')}</strong></p>{#if p.total}<span class="tnum">{progressLabel(p)}</span>{/if}</div>
        <progress max={p.total || 1} value={p.total ? p.done : undefined} aria-label={t('Avancement de la première synchronisation')} aria-valuetext={p.total ? progressLabel(p) : undefined}></progress>
        <p>{t('Vous pouvez continuer à utiliser Khairan pendant ce temps.')}</p>
      </div>
    </div>
  {/if}

  <div class="ways">
    <SyncDirect {status} />
    <SyncSpace {status} />
    <NotesSyncSection />
  </div>

  {#if linked}
    <h2 class="group-title">{t('Avec tous vos appareils')}</h2>
    <div class="row wrap">
      {#if canSync}<button type="button" class="btn" onclick={syncNow}><Icon name="refresh" size={14} />{t('Synchroniser maintenant')}</button>{/if}
      <button type="button" class="btn danger" onclick={leave}>{t('Ne plus synchroniser')}</button>
    </div>
  {/if}
  <p class="key">{t('Tout est chiffré avant de partir et la clé reste sur vos appareils, sauf dans un dossier ou un dépôt git, où vos fichiers restent lisibles.')}</p>
</div>

<style>
  /* No word alone on the last line, where the web view can do it. */
  .sync { text-wrap: pretty; }
  .intro { margin: 20px 0 0; line-height: 1.5; }
  .never { display: flex; align-items: baseline; gap: 7px; margin: 8px 0 16px; font-weight: 500; line-height: 1.5; }
  .never > :global(.icon) { align-self: center; color: var(--accent-text); }
  .notice { display: flex; align-items: flex-start; gap: 10px; margin-bottom: 10px; padding: 12px 16px; border: 1px solid var(--accent-line); border-radius: var(--radius-lg); background: var(--accent-soft); font-size: var(--fs-ui); line-height: 1.5; }
  .notice > :global(.icon) { margin-top: 2px; }
  .notice.warn { border-color: color-mix(in srgb, var(--warn) 35%, transparent); background: var(--warn-soft); }
  .notice.warn > :global(.icon) { color: var(--warn-text); }
  .notice.err { border-color: color-mix(in srgb, var(--err) 35%, transparent); background: var(--err-soft); }
  .notice.err > :global(.icon) { color: var(--err-text); }
  .notice .btn.danger { color: var(--err-text); }
  progress { width: 100%; height: 8px; accent-color: var(--accent); }
  .group-title { margin: 28px 0 10px 4px; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); letter-spacing: 0.01em; }
  .key { margin-top: 16px; font-size: var(--fs-ui); line-height: 1.5; color: var(--text-2); }
</style>
