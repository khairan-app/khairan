<script lang="ts">
  // « Par votre espace en ligne »: the folder of a cloud drive the encrypted files go through, chosen among
  // those found on this computer or anywhere else, how it goes, and how to change or stop it. A folder
  // the user's other computers use already asks for the code of one of them.
  import { api } from '../../lib/api';
  import { serviceName, spaceLine, spaceOptions } from '../../lib/deviceSync';
  import { applySync, putDeviceSync } from '../../lib/deviceSync.svelte';
  import { errorCode, SPACE_OF_OTHERS } from '../../lib/errors';
  import { t } from '../../lib/i18n.svelte';
  import type { DeviceSyncStatus } from '../../lib/types';
  import { refocusList, selectDialog, toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import SyncJoin from './SyncJoin.svelte';
  import SyncLinks from './SyncLinks.svelte';
  import SyncWay from './SyncWay.svelte';

  let { status }: { status: DeviceSyncStatus | null } = $props();
  const space = $derived(status?.space ?? null);
  /** What was focused went away with the choice or the folder: back to the block's first button. */
  const refocus = () => refocusList(document.getElementById('sync-space'), 'button', 0);

  /** The last choice of the list: the system's folder picker (no folder has this path). */
  const OTHER = '';
  /** The folder chosen last, when it is the one of other computers this one is not linked to. */
  let theirs = $state<string | null>(null);

  async function choose() {
    let dir: string | null = null;
    theirs = null;
    try {
      const found = await api.deviceSyncSpaces();
      const value = await selectDialog({
        title: t('Choisir votre espace en ligne'),
        message: found.length
          ? t('Khairan y crée un dossier « Khairan » et n’y met que des fichiers chiffrés.')
          : t('Aucun espace en ligne trouvé sur cet ordinateur. Choisissez vous-même un dossier : Khairan y crée un dossier « Khairan » et n’y met que des fichiers chiffrés.'),
        label: t('Espace en ligne'),
        options: [...spaceOptions(found), { value: OTHER, label: t('Un autre dossier…') }],
        value: found.find((c) => c.dir === space?.dir)?.dir,
        confirm: t('Choisir'),
      });
      dir = value === OTHER ? await api.pickFolder() : value;
      if (!dir) return;
      putDeviceSync(await api.deviceSyncSetSpace(dir));
      toast(t('Khairan utilise cet espace en ligne.'));
      await refocus();
    } catch (e) {
      if (errorCode(e) === SPACE_OF_OTHERS) theirs = dir;
      else toastError(e);
    }
  }
  async function joined() {
    theirs = null;
    await refocus();
  }

  async function stop() {
    if (!(await applySync(() => api.deviceSyncSetSpace(null)))) return;
    toast(t('Khairan n’utilise plus cet espace en ligne. Les fichiers déjà écrits y restent.'));
    await refocus();
  }
</script>

<SyncWay
  id="sync-space"
  title={t('Par votre espace en ligne')}
  what={t('iCloud, Google Drive, OneDrive, Dropbox ou Nextcloud. Fichiers chiffrés. Marche aussi quand l’ordinateur est éteint.')}
  used={!!space && !status?.paused}
  paused={!!space && !!status?.paused}
>
  {#snippet control()}
    {#if !space && !status?.paused}
      <button type="button" class="btn" disabled={!status} onclick={choose} aria-describedby="sync-space-title">{t('Choisir…')}</button>
    {/if}
  {/snippet}
  {#if status && theirs}
    <div class="theirs">
      <p>{t('Vos autres ordinateurs utilisent déjà ce dossier : reliez celui-ci à l’un d’eux.')} <span class="dir">{theirs}</span></p>
      <SyncJoin linked={status.devices.length > 0} dir={theirs} onclose={joined} />
    </div>
  {/if}
  {#if status && space}
    <div class="space">
      <Icon name="folder" size={18} />
      <div class="grow">
        <p class="name">{serviceName(space.service)}</p>
        <p class="dir">{space.dir}</p>
        <p class="line" class:warn={space.state === 'missing'} class:err={space.state === 'error'}>{spaceLine(space)}</p>
      </div>
      {#if !status.paused}
        <div class="row wrap acts">
          <button type="button" class="btn sm" onclick={choose}>{t('Changer…')}</button>
          <button type="button" class="btn sm" onclick={stop}>{t('Arrêter')}</button>
        </div>
      {/if}
    </div>
    <!-- With the direct way off, this one is all that links the devices: they are listed here. -->
    {#if !status.direct.on && !status.paused}<SyncLinks {status} />{/if}
    <p class="note">
      {t('Seuls vos appareils reliés peuvent lire ces fichiers. Choisissez le même dossier sur chacun d’eux.')}
      {t('Ce n’est pas une sauvegarde : si vous perdez tous vos appareils reliés, la clé est perdue et ces fichiers ne peuvent plus être lus.')}
    </p>
  {/if}
</SyncWay>

<style>
  .space { display: flex; align-items: center; gap: 12px; margin-top: 12px; padding: 10px 0; border-top: 1px solid var(--line); }
  .space > :global(.icon) { color: var(--text-2); }
  .name { font-weight: 600; }
  .dir { font-family: var(--mono); font-size: 11.5px; line-height: 1.5; color: var(--text-2); overflow-wrap: anywhere; }
  .line { font-size: var(--fs-ui); line-height: 1.45; color: var(--text-2); overflow-wrap: anywhere; }
  .line.warn { color: var(--warn-text); }
  .line.err { color: var(--err-text); }
  .theirs { display: flex; flex-direction: column; gap: 12px; margin-top: 12px; line-height: 1.5; }
  .note { margin-top: 12px; font-size: var(--fs-meta); line-height: 1.5; color: var(--text-2); }
  .acts { justify-content: flex-end; }
</style>
