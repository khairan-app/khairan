<script lang="ts">
  // What waits for the user on a link with a folder on disk (#1245), in the Notes list (the place
  // shown is synced) and in Settings: many files gone at once (« Reprendre » writes them again from
  // the notes, « Mettre à la corbeille » trashes their notes), the folder missing, the project made
  // confidential, the folder that no computer keeps any more, conflict copies, and wikilinks still
  // naming renamed notes by their old name when too many notes hold one to be changed without asking
  // (#1279). Nothing is shown while the link is fine. `whole` (Settings): the folder that another
  // computer keeps too, or that waits for the user's devices, though nothing is wrong.
  import { t, tn } from '../i18n.svelte';
  import { keepFolderHere, resumeLink, updateRenamedWikilinks } from '../memoSync.svelte';
  import type { MemoSyncLink } from '../types';
  import Icon from './Icon.svelte';

  let { link, whole = false }: { link: MemoSyncLink; whole?: boolean } = $props();
  let busy = $state(false);

  async function act(work: () => Promise<void>) {
    busy = true;
    try {
      await work();
    } finally {
      busy = false;
    }
  }
  const resume = (deletions?: 'trash' | 'restore') => act(() => resumeLink(link, deletions));
  const rename = (update: boolean) => act(() => updateRenamedWikilinks(link, update));
  const keep = (apart: boolean) => act(() => keepFolderHere(link, apart));

  const wikilinks = $derived(link.state === 'active' || link.state === 'syncing' ? link.pending_wikilinks : null);
</script>

{#if link.waiting}
  {#if whole}
    <div class="banner" role="status" data-memo-sync-banner="waiting">
      <Icon name="clock" size={14} />
      <p class="grow">{t('En attente : vos appareils se synchronisent pour la première fois.')}</p>
    </div>
  {/if}
{:else if link.state === 'paused_elsewhere' && link.kept_by !== null}
  {#if whole}
    <div class="banner" role="status" data-memo-sync-banner="kept_elsewhere">
      <Icon name="laptop" size={14} />
      <div class="grow col">
        <p>
          <strong>{t('« {name} » tient déjà ce dossier à jour.', { name: link.kept_by })}</strong>
          {t('Khairan n’y touche pas ici, pour que les deux n’écrivent pas les mêmes fichiers. Vos notes restent synchronisées.')}
        </p>
        <p class="small muted">{t('« Le tenir à jour ici » : cet ordinateur prend la suite. « Tenir les deux à jour » : seulement si ce sont deux dossiers séparés, sans cloud ni git entre eux.')}</p>
        <div class="row acts">
          <button type="button" class="btn sm" disabled={busy} onclick={() => keep(false)}>{t('Le tenir à jour ici')}</button>
          <button type="button" class="btn sm" disabled={busy} onclick={() => keep(true)}>{t('Tenir les deux à jour')}</button>
        </div>
      </div>
    </div>
  {/if}
{:else if link.state === 'paused_elsewhere'}
  <div class="banner warn" role="status" data-memo-sync-banner="paused_elsewhere">
    <Icon name="warn" size={14} />
    <div class="grow col">
      <p><strong>{t('Plus aucun ordinateur ne tient ce dossier à jour.')}</strong> {t('Vos notes n’y sont plus écrites.')}</p>
      <p class="small muted mono">{link.dir}</p>
      <div class="row acts">
        <button type="button" class="btn sm" disabled={busy} onclick={() => keep(false)}>{t('Le tenir à jour ici')}</button>
      </div>
    </div>
  </div>
{:else if link.state === 'paused_deletions'}
  <div class="banner warn" role="status" data-memo-sync-banner="paused_deletions">
    <Icon name="warn" size={14} />
    <div class="grow col">
      <p>
        <strong>{tn(link.pending_deletions, '{n} fichier a disparu du dossier synchronisé.', '{n} fichiers ont disparu du dossier synchronisé.')}</strong>
        {t('La synchronisation est en pause et aucune note n’est mise à la corbeille sans votre accord.')}
      </p>
      <p class="small muted mono">{link.dir}</p>
      <p class="small muted">{t('« Reprendre » réécrit les fichiers à partir des notes ; « Mettre à la corbeille » y met leurs notes pendant 30 jours.')}</p>
      <div class="row acts">
        <button type="button" class="btn sm" disabled={busy} onclick={() => resume('restore')}>{t('Reprendre')}</button>
        <button type="button" class="btn sm" disabled={busy} onclick={() => resume('trash')}>{t('Mettre à la corbeille')}</button>
      </div>
    </div>
  </div>
{:else if link.state === 'missing'}
  <div class="banner err" role="status" data-memo-sync-banner="missing">
    <Icon name="warn" size={14} />
    <div class="grow col">
      <p><strong>{t('Dossier synchronisé introuvable.')}</strong> {t('Rien n’est mis à la corbeille ; la synchronisation reprend quand le dossier revient (disque branché, dossier rétabli).')}</p>
      <p class="small muted mono">{link.dir}</p>
      <div class="row acts">
        <button type="button" class="btn sm" disabled={busy} onclick={() => resume()}>{t('Réessayer')}</button>
      </div>
    </div>
  </div>
{:else if link.state === 'paused_confidential'}
  <div class="banner warn" role="status" data-memo-sync-banner="paused_confidential">
    <Icon name="lock" size={14} />
    <p class="grow">{t('Le projet est confidentiel : rien n’est écrit dans ce dossier. Les fichiers déjà écrits y restent.')}</p>
  </div>
{:else if link.conflicts}
  <div class="banner warn" role="status" data-memo-sync-banner="conflicts">
    <Icon name="warn" size={14} />
    <p class="grow">{tn(link.conflicts, '{n} note a été modifiée des deux côtés : la version du dossier est dans une note « (conflit …) ».', '{n} notes ont été modifiées des deux côtés : les versions du dossier sont dans des notes « (conflit …) ».')}</p>
  </div>
{/if}
{#if wikilinks}
  <div class="banner warn" role="status" data-memo-sync-banner="wikilinks">
    <Icon name="link2" size={14} />
    <div class="grow col">
      <p>
        <strong>{wikilinks.renamed === 1
          ? t('« {title} » a été renommée.', { title: wikilinks.title })
          : tn(wikilinks.renamed, '{n} note a été renommée.', '{n} notes ont été renommées.')}</strong>
        {tn(wikilinks.notes, '{n} note la cite encore par son ancien nom.', '{n} notes citent encore un ancien nom.')}
      </p>
      <p class="small muted">{t('« Mettre à jour » écrit le nouveau nom dans ces notes et dans leurs fichiers ; « Laisser » garde ces liens tels quels.')}</p>
      <div class="row acts">
        <button type="button" class="btn sm" disabled={busy} onclick={() => rename(true)}>{t('Mettre à jour')}</button>
        <button type="button" class="btn sm" disabled={busy} onclick={() => rename(false)}>{t('Laisser')}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .banner { display: flex; align-items: flex-start; gap: 8px; padding: 9px 11px; border: 1px solid var(--line-strong); border-radius: 10px; background: var(--surface-2); font-size: 12.5px; line-height: 1.45; color: var(--text); }
  .banner > :global(.icon) { flex: none; margin-top: 2px; }
  .banner.warn { background: var(--warn-soft); border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent); }
  .banner.warn > :global(.icon) { color: var(--warn-text); }
  .banner.err { background: var(--err-soft); border: 1px solid color-mix(in srgb, var(--err) 35%, transparent); }
  .banner.err > :global(.icon) { color: var(--err-text); }
  .col { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .mono { font-family: var(--mono); font-size: var(--fs-micro); overflow-wrap: anywhere; }
  .acts { gap: 6px; flex-wrap: wrap; margin-top: 2px; }
</style>
