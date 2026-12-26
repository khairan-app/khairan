<script lang="ts">
  // Every place of the notes: projects, their folders, tags, and the trash.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { folderKey, placeOf, rootKey, treeRows, type TreeRow } from '../../lib/memoFolders';
  import { loadFolders, memoFolders, notesPlace, readPlaceOptions, showFolder, showRoot, useFolders } from '../../lib/memoFolders.svelte';
  import { projects } from '../../lib/projects.svelte';
  import { confirmDialog, promptDialog, selectDialog, toast, toastError } from '../../lib/ui.svelte';
  import { line } from '../gestures';
  import { nav, push, restart } from '../nav.svelte';
  import { count, tn } from '../numbers';
  import { place } from '../place.svelte';
  import { sheets } from '../sheets.svelte';
  import Ico from './Ico.svelte';
  import Sheet from './Sheet.svelte';

  onMount(() => useFolders());
  const tree = $derived(memoFolders.tree);
  // A phone's list is short enough to be shown open.
  const open = $derived(new Set([...tree.roots.map((r) => rootKey(r.project_id)), ...projects.list.map((p) => rootKey(p.id)), rootKey(null), ...tree.folders.map((f) => folderKey(f.id))]));
  const rows = $derived(treeRows(tree, projects.list, open));
  const loose = $derived(rows.filter((r) => r.projectId === null));
  const filed = $derived(rows.filter((r) => r.projectId !== null));
  const total = $derived(tree.roots.reduce((n, r) => n + r.total, 0));
  const all = $derived(notesPlace.project === 'all' && notesPlace.folder === null && !place.tag);
  const close = () => (sheets.folders = false);

  function show(run: () => void) {
    place.tag = '';
    run();
    // Beside its list, the note open stays.
    if (!nav.two) restart('notes');
    nav.tab = 'notes';
    close();
  }
  const showAll = () => {
    notesPlace.project = 'all';
    notesPlace.folder = null;
  };
  const isOn = (r: TreeRow) => !place.tag && (r.folder ? notesPlace.folder === r.folder.id : notesPlace.folder === null && notesPlace.project === (r.projectId === null ? 'none' : String(r.projectId)));

  async function create() {
    const what = await selectDialog({
      title: t('Créer'),
      label: t('Créer'),
      value: '',
      options: [
        { value: 'folder', label: t('Un dossier') },
        { value: 'project', label: t('Un projet') },
      ],
    });
    if (!what) return;
    const name = (await promptDialog({ title: what === 'project' ? t('Nouveau projet') : t('Nouveau dossier'), label: what === 'project' ? t('Nom du projet') : t('Nom du dossier'), confirm: t('Créer') }))?.trim();
    if (!name) return;
    try {
      if (what === 'project') {
        await api.createProject(name);
        return;
      }
      const options = (await readPlaceOptions()).map((o) => ({ value: o.value, label: `${'\u00a0\u00a0\u00a0'.repeat(o.depth)}${o.label ?? t('Sans projet')}` }));
      const chosen = options.length > 1 ? await selectDialog({ title: t('Où le ranger ?'), label: t('Destination'), options, value: '' }) : options[0]?.value;
      const at = chosen ? placeOf(chosen, memoFolders.tree) : null;
      if (!at) return;
      await api.createMemoFolder(name, at.folderId !== null ? { parentId: at.folderId } : { projectId: at.projectId });
      await loadFolders();
    } catch (e) {
      toastError(e);
    }
  }

  async function change(r: TreeRow) {
    const f = r.folder;
    if (!f) return;
    const what = await selectDialog({
      title: f.name,
      label: f.name,
      value: '',
      options: [
        { value: 'rename', label: t('Renommer') },
        { value: 'delete', label: t('Supprimer') },
      ],
    });
    try {
      if (what === 'rename') {
        const name = (await promptDialog({ title: t('Renommer le dossier'), label: t('Nom du dossier'), value: f.name, confirm: t('Renommer') }))?.trim();
        if (name && name !== f.name) await api.renameMemoFolder(f.id, name);
      } else if (what === 'delete') {
        const ok = await confirmDialog({
          title: t('Supprimer le dossier « {name} » ?', { name: f.name }),
          message: f.total
            ? tn(f.total, 'Ses sous-dossiers sont supprimés aussi, et sa note va dans la corbeille pendant 30 jours.', 'Ses sous-dossiers sont supprimés aussi, et ses {n} notes vont dans la corbeille pendant 30 jours.')
            : t('Ses sous-dossiers sont supprimés aussi. Il ne contient aucune note.'),
          confirm: t('Supprimer'),
          danger: true,
        });
        if (!ok) return;
        const trashed = await api.deleteMemoFolder(f.id);
        toast(trashed ? tn(trashed, 'Dossier supprimé, {n} note mise à la corbeille.', 'Dossier supprimé, {n} notes mises à la corbeille.') : t('Dossier supprimé.'), 'ok');
      } else return;
      await loadFolders();
    } catch (e) {
      toastError(e);
    }
  }
</script>

{#snippet row(r: TreeRow)}
  <div class="tr" class:on={isOn(r)} use:line={r.folder ? { onHold: () => void change(r) } : {}}>
    <button type="button" class="to" style:--in="{14 + 33 * (r.level - 1)}px" aria-current={isOn(r) ? 'true' : undefined} onclick={() => show(() => (r.folder ? showFolder(r.folder.id) : showRoot(r.projectId)))}>
      <Ico name={r.folder ? 'folder' : r.projectId === null ? 'note' : 'project'} size={20} />
      <span>{r.label ?? t('Sans projet')}</span>
      <em>{count(r.total)}</em>
    </button>
    {#if r.folder && isOn(r)}<button type="button" class="tap dots" aria-label={t('Actions sur « {name} »', { name: r.folder.name })} onclick={() => void change(r)}><Ico name="dots" size={20} /></button>{/if}
  </div>
{/snippet}

<Sheet title={t('Dossiers')} onclose={close} tall>
  {#snippet right()}<button type="button" class="rb in tap" aria-label={t('Nouveau dossier ou projet')} onclick={() => void create()}><Ico name="plus" size={20} stroke={1.9} /></button>{/snippet}
  <div class="cd">
    <div class="tr" class:on={all}>
      <button type="button" class="to" aria-current={all ? 'true' : undefined} onclick={() => show(showAll)}><Ico name="notes" size={20} /><span>{t('Toutes les notes')}</span><em>{count(total)}</em></button>
    </div>
    {#each loose as r (r.key)}{@render row(r)}{/each}
  </div>
  {#if filed.length}
    <h3 class="st up">{t('Projets')}</h3>
    <div class="cd">{#each filed as r (r.key)}{@render row(r)}{/each}</div>
  {/if}
  {#if place.tags.length}
    <h3 class="st up">{t('Étiquettes')}</h3>
    <div class="cps wrapped tight">
      {#each place.tags as x (x.tag)}
        <button type="button" class="cp f tap" class:on={place.tag === x.tag} aria-pressed={place.tag === x.tag} onclick={() => show(() => { showAll(); place.tag = x.tag; })}><Ico name="tag" size={15} stroke={1.8} /><span>{x.tag} {x.memos}</span></button>
      {/each}
    </div>
  {/if}
  <div class="cd bin">
    <div class="tr">
      <button type="button" class="to" onclick={() => { close(); push({ kind: 'trash', of: 'notes' }); }}><Ico name="trash" size={20} /><span>{t('Corbeille')}</span><em>{t('Vidée après 30 jours')}</em></button>
    </div>
  </div>
</Sheet>

<style>
  .tr { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: stretch; }
  .to { display: grid !important; grid-template-columns: 22px minmax(0, 1fr) auto; gap: 11px; align-items: center; min-height: max(45px, var(--touch)); padding: 6px 14px 6px var(--in, 14px) !important; font-size: 1.65rem !important; line-height: 1.3 !important; }
  .to :global(.icon) { color: var(--accent-text); }
  .to span { overflow-wrap: anywhere; }
  .to em { font-style: normal; font-size: 1.45rem; color: var(--text-3); }
  .on { background: var(--accent-soft); }
  .on .to { font-weight: 600 !important; color: var(--accent-text) !important; }
  .on .to em { font-weight: 400; color: var(--text-2); }
  .dots { padding-right: 14px !important; color: var(--accent-text) !important; }
  .tight { margin-top: 0; }
  .bin { margin-top: 20px; }
  .bin .to { grid-template-columns: 22px minmax(min-content, 1fr) auto; }
  .bin .to span { overflow-wrap: normal; }
  :global(.xl) .bin .to { grid-template-columns: 22px minmax(0, 1fr); }
  :global(.xl) .bin em { grid-column: 2; }
</style>
