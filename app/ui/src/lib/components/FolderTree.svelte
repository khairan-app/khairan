<script lang="ts">
  // The note folders' tree (#1221), in the sidebar under « Notes »: the projects (and « Sans
  // projet ») with their nested folders. A click (or Enter) shows that place's notes in the list;
  // folders are created, renamed, moved (drag and drop, or « Déplacer… ») and deleted here, and
  // notes imported into one (« Importer des notes ici… », #1243), and a project or a folder kept in
  // sync with a folder on disk (« Synchroniser avec un dossier… », #1245; a badge on linked rows).
  // Keyboard: the WAI-ARIA tree pattern (arrows, Home/End, Enter), F2 renames, Delete deletes.
  import { onMount, tick } from 'svelte';
  import { api } from '../api';
  import { t, tn } from '../i18n.svelte';
  import { projects } from '../projects.svelte';
  import { router, navigate } from '../router.svelte';
  import { confirmDialog, promptDialog, selectDialog, toast, toastError } from '../ui.svelte';
  import { folderKey, placeOf, rootKey, subtreeIds, treeRows, type Place, type TreeRow } from '../memoFolders';
  import { expandedNodes, loadFolders, memoFolders, notesPlace, readPlaceOptions, setExpanded, showFolder, showRoot, useFolders } from '../memoFolders.svelte';
  import { NOTE_DRAG_TYPE, draggedNote } from '../noteDrag';
  import { openMemoImport } from '../memoImport.svelte';
  import { linkBlocker, linkForRow, syncStatus } from '../memoSync';
  import { memoSync, openMemoSync, unlinkMemoSync, useMemoSync } from '../memoSync.svelte';
  import { openContextMenu } from '../contextMenu.svelte';
  import Icon from './Icon.svelte';
  import Menu, { type MenuItem } from './Menu.svelte';

  onMount(() => useFolders());
  onMount(() => useMemoSync());

  const expanded = $derived(new Set(expandedNodes.keys));
  const rows = $derived(treeRows(memoFolders.tree, projects.list, expanded));
  /** The row the list shows. */
  const selectedKey = $derived(
    notesPlace.folder !== null ? folderKey(notesPlace.folder) : notesPlace.project === 'all' ? null : rootKey(notesPlace.project === 'none' ? null : Number(notesPlace.project)),
  );
  /** The row holding `tabindex="0"`, and the one the actions menu acts on. */
  let focusKey = $state<string | null>(null);
  const current = $derived(rows.find((r) => r.key === (focusKey ?? selectedKey)) ?? rows.find((r) => r.key === selectedKey) ?? rows[0] ?? null);
  let treeEl: HTMLElement | undefined = $state();

  const rowLabel = (r: TreeRow) => r.label ?? t('Sans projet');
  /** Each linked row's link and state, by row key. */
  const synced = $derived(
    new Map(
      rows.flatMap((r) => {
        const link = linkForRow(memoSync.links, r);
        return link ? [[r.key, { link, status: syncStatus(link) }] as const] : [];
      }),
    ),
  );
  function focusRow(key: string) {
    focusKey = key;
    void tick().then(() => treeEl?.querySelector<HTMLElement>(`[data-tree-key="${key}"]`)?.focus());
  }

  function select(r: TreeRow) {
    focusKey = r.key;
    if (r.folder) showFolder(r.folder.id);
    else showRoot(r.projectId);
    // From a note's page the list stays, the note too; from elsewhere, the Notes page.
    if (router.route.parts[0] !== 'notes') navigate('/notes');
  }

  function toggle(r: TreeRow, open = !expanded.has(r.key)) {
    if (r.hasChildren) setExpanded(r.key, open);
  }

  function onkeydown(e: KeyboardEvent) {
    const i = rows.findIndex((r) => r.key === current?.key);
    const r = rows[i];
    if (!r) return;
    const go = (to: TreeRow | undefined) => {
      if (!to) return;
      e.preventDefault();
      focusRow(to.key);
    };
    switch (e.key) {
      case 'ArrowDown':
        return go(rows[i + 1]);
      case 'ArrowUp':
        return go(rows[i - 1]);
      case 'Home':
        return go(rows[0]);
      case 'End':
        return go(rows[rows.length - 1]);
      case 'ArrowRight':
        e.preventDefault();
        if (r.hasChildren && !expanded.has(r.key)) toggle(r, true);
        else if (r.hasChildren) go(rows[i + 1]);
        return;
      case 'ArrowLeft':
        e.preventDefault();
        if (r.hasChildren && expanded.has(r.key)) toggle(r, false);
        else if (r.parentKey) focusRow(r.parentKey);
        return;
      case 'Enter':
      case ' ':
        e.preventDefault();
        return select(r);
      case 'F2':
        if (r.folder) {
          e.preventDefault();
          void rename(r);
        }
        return;
      case 'Delete':
      case 'Backspace':
        if (r.folder) {
          e.preventDefault();
          void remove(r);
        }
        return;
    }
  }

  const archivedProject = (id: number | null) => id !== null && !!projects.list.find((p) => p.id === id)?.archived;

  /** The folders and notes of a confidential project are confidential: said before a move makes them so for good. */
  const secretProject = (id: number | null) => id !== null && !!projects.list.find((p) => p.id === id)?.confidential;

  async function create(at: TreeRow | null) {
    const parent = at?.folder ?? null;
    const projectId = at ? at.projectId : null;
    const name = await promptDialog({
      title: parent ? t('Nouveau sous-dossier de « {name} »', { name: parent.name }) : t('Nouveau dossier dans « {name} »', { name: at ? rowLabel(at) : t('Sans projet') }),
      label: t('Nom du dossier'),
      confirm: t('Créer'),
    });
    if (name === null) return;
    try {
      const f = await api.createMemoFolder(name, parent ? { parentId: parent.id } : { projectId });
      if (at) setExpanded(at.key, true);
      await loadFolders();
      focusRow(folderKey(f.id));
    } catch (e) {
      toastError(e);
    }
  }

  async function rename(r: TreeRow) {
    if (!r.folder) return;
    const name = await promptDialog({ title: t('Renommer le dossier'), label: t('Nom du dossier'), value: r.folder.name, confirm: t('Renommer') });
    if (name === null || name === r.folder.name) return;
    try {
      await api.renameMemoFolder(r.folder.id, name);
      await loadFolders();
      focusRow(r.key);
    } catch (e) {
      toastError(e);
    }
  }

  async function remove(r: TreeRow) {
    if (!r.folder) return;
    const n = r.folder.total;
    const ok = await confirmDialog({
      title: t('Supprimer le dossier « {name} » ?', { name: r.folder.name }),
      message: n
        ? tn(n, 'Ses sous-dossiers sont supprimés aussi, et sa note va dans la corbeille pendant 30 jours.', 'Ses sous-dossiers sont supprimés aussi, et ses {n} notes vont dans la corbeille pendant 30 jours.')
        : t('Ses sous-dossiers sont supprimés aussi. Il ne contient aucune note.'),
      confirm: t('Supprimer'),
      danger: true,
    });
    if (!ok) return;
    try {
      const trashed = await api.deleteMemoFolder(r.folder.id);
      const next = r.parentKey;
      await loadFolders();
      if (next) focusRow(next);
      toast(trashed ? tn(trashed, 'Dossier supprimé, {n} note mise à la corbeille.', 'Dossier supprimé, {n} notes mises à la corbeille.') : t('Dossier supprimé.'));
    } catch (e) {
      toastError(e);
    }
  }

  /** Moves the folder `id` to `to`; a confidential project is confirmed first. */
  async function moveFolder(id: number, to: Place) {
    const f = memoFolders.tree.folders.find((x) => x.id === id);
    if (!f) return;
    if (to.folderId === f.parent_id && to.projectId === f.project_id && (to.folderId !== null || f.parent_id === null)) return;
    if (to.projectId !== f.project_id && secretProject(to.projectId) && f.total > 0) {
      const ok = await confirmDialog({
        title: t('Déplacer « {name} » dans un projet confidentiel ?', { name: f.name }),
        message: t('Ses notes deviendront confidentielles et le resteront si le dossier en sort.'),
        confirm: t('Déplacer'),
      });
      if (!ok) return;
    }
    try {
      await api.moveMemoFolder(id, to.folderId !== null ? { parentId: to.folderId } : { projectId: to.projectId });
      setExpanded(to.folderId !== null ? folderKey(to.folderId) : rootKey(to.projectId), true);
      await loadFolders();
      focusRow(folderKey(id));
    } catch (e) {
      toastError(e);
    }
  }

  async function move(r: TreeRow) {
    if (!r.folder) return;
    const options = (await readPlaceOptions(r.folder.id, r.folder.project_id)).map((o) => ({
      value: o.value,
      label: `${'   '.repeat(o.depth)}${o.label ?? t('Sans projet')}`,
    }));
    const value = await selectDialog({
      title: t('Déplacer le dossier « {name} »', { name: r.folder.name }),
      label: t('Destination'),
      options,
      value: r.folder.parent_id !== null ? folderKey(r.folder.parent_id) : rootKey(r.folder.project_id),
      confirm: t('Déplacer'),
    });
    const to = value ? placeOf(value, memoFolders.tree) : null;
    if (to) await moveFolder(r.folder.id, to);
  }

  /** Moves a note dropped on a row; a confidential project is said by the core's rules (the note becomes confidential). */
  async function moveNote(id: number, to: Place) {
    try {
      await api.moveMemo(id, to.folderId !== null ? { folderId: to.folderId } : { projectId: to.projectId });
    } catch (e) {
      toastError(e);
    }
  }

  /** The actions on a row: from the « … » button for the current one, from a right-click for any. */
  function itemsFor(r: TreeRow | null): MenuItem[] {
    const link = r ? (synced.get(r.key)?.link ?? null) : null;
    const place = r ? { projectId: r.projectId, folderId: r.folder?.id ?? null } : null;
    const blocker = place ? linkBlocker(place, memoSync.links, memoFolders.tree.folders, projects.list) : null;
    return [
      { label: r?.folder ? t('Nouveau sous-dossier…') : t('Nouveau dossier…'), icon: 'plus', action: () => create(r) },
      { label: t('Renommer…'), icon: 'pencil', action: () => (r ? rename(r) : undefined), disabled: !r?.folder, hint: 'F2' },
      { label: t('Déplacer…'), icon: 'folder', action: () => (r ? move(r) : undefined), disabled: !r?.folder },
      {
        label: t('Importer des notes ici…'),
        icon: 'download',
        action: () => (place ? openMemoImport(place) : undefined),
        disabled: !r || archivedProject(r.projectId),
      },
      link
        ? { label: t('Délier le dossier…'), icon: 'link2', action: () => void unlinkMemoSync(link), title: link.dir }
        : {
            label: t('Synchroniser avec un dossier…'),
            icon: 'link2',
            action: () => (r && place ? openMemoSync({ ...place, name: rowLabel(r) }) : undefined),
            disabled: !r || blocker !== null,
            title: blocker ?? undefined,
          },
      { label: t('Supprimer…'), icon: 'trash', action: () => (r ? remove(r) : undefined), disabled: !r?.folder, separatorBefore: true, danger: true },
    ];
  }
  const menuItems = $derived(itemsFor(current));

  // ---- Drag and drop: a folder onto a folder or a root, a note of the list onto either ----
  const FOLDER_DRAG_TYPE = 'application/x-khairan-folder';
  let draggedFolder: number | null = null;
  let dropKey = $state<string | null>(null);

  function ondragstart(e: DragEvent, r: TreeRow) {
    if (!r.folder || !e.dataTransfer) return;
    draggedFolder = r.folder.id;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData(FOLDER_DRAG_TYPE, String(r.folder.id));
  }
  function ondragend() {
    draggedFolder = null;
    dropKey = null;
  }
  /** Whether what is dragged can go on `r`: never a folder into itself or one of its sub-folders. */
  function accepts(e: DragEvent, r: TreeRow): boolean {
    const types = e.dataTransfer?.types ?? [];
    if (types.includes(NOTE_DRAG_TYPE)) return true;
    if (!types.includes(FOLDER_DRAG_TYPE) || draggedFolder === null) return false;
    return !r.folder || !subtreeIds(memoFolders.tree.folders, draggedFolder).has(r.folder.id);
  }
  function ondragover(e: DragEvent, r: TreeRow) {
    if (!accepts(e, r)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    dropKey = r.key;
  }
  function ondragleave(r: TreeRow) {
    if (dropKey === r.key) dropKey = null;
  }
  function ondrop(e: DragEvent, r: TreeRow) {
    if (!accepts(e, r)) return;
    e.preventDefault();
    dropKey = null;
    const to: Place = { projectId: r.projectId, folderId: r.folder?.id ?? null };
    const note = Number(e.dataTransfer?.getData(NOTE_DRAG_TYPE) || draggedNote.id || NaN);
    const folder = draggedFolder;
    draggedFolder = null;
    if (folder !== null) void moveFolder(folder, to);
    else if (Number.isInteger(note)) void moveNote(note, to);
  }
</script>

<div class="folders" data-folder-tree>
  <div class="head">
    <span class="grow label" id="folder-tree-label">{t('Dossiers')}</span>
    <button type="button" class="icon-btn" title={t('Nouveau dossier')} aria-label={t('Nouveau dossier')} onclick={() => create(current)} data-folder-new>
      <Icon name="plus" size={13} />
    </button>
    <Menu icon="dots" items={menuItems} title={current ? t('Actions sur « {name} »', { name: rowLabel(current) }) : t('Actions sur les dossiers')} />
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (the tree's arrow keys, delegated from its items: WAI-ARIA tree pattern) -->
  <ul class="tree" role="tree" aria-labelledby="folder-tree-label" bind:this={treeEl} {onkeydown}>
    {#each rows as r (r.key)}
      {@const open = expanded.has(r.key)}
      {@const sync = synced.get(r.key)}
      <!-- svelte-ignore a11y_click_events_have_key_events (Enter and Space select it through the tree's delegated keys: WAI-ARIA tree pattern) -->
      <li
        role="treeitem"
        class="node"
        class:root={r.kind === 'root'}
        class:sel={selectedKey === r.key}
        class:drop={dropKey === r.key}
        style:--level={r.level}
        aria-level={r.level}
        aria-expanded={r.hasChildren ? open : undefined}
        aria-selected={selectedKey === r.key}
        aria-label={`${rowLabel(r)}, ${tn(r.total, '{n} note', '{n} notes')}${sync ? `, ${sync.status.text}` : ''}`}
        tabindex={current?.key === r.key ? 0 : -1}
        draggable={r.folder ? 'true' : undefined}
        data-tree-key={r.key}
        onclick={() => select(r)}
        onfocus={() => (focusKey = r.key)}
        oncontextmenu={(e) => {
          focusKey = r.key;
          openContextMenu(e, t('Actions sur « {name} »', { name: rowLabel(r) }), itemsFor(r));
        }}
        ondragstart={(e) => ondragstart(e, r)}
        ondragend={ondragend}
        ondragover={(e) => ondragover(e, r)}
        ondragleave={() => ondragleave(r)}
        ondrop={(e) => ondrop(e, r)}
      >
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (the arrow keys open and close a node: WAI-ARIA tree pattern) -->
        <span
          class="twisty"
          class:open
          class:none={!r.hasChildren}
          aria-hidden="true"
          onclick={(e) => {
            e.stopPropagation();
            toggle(r);
          }}
        ><Icon name="chevron" size={11} /></span>
        <Icon name={r.kind === 'root' ? (r.projectId === null ? 'notes' : 'project') : 'folder'} size={13} />
        <span class="grow ellipsis name">{rowLabel(r)}</span>
        {#if sync}
          <span class="sync {sync.status.tone}" title={sync.status.text} aria-hidden="true" data-sync-badge={sync.status.tone}>
            <Icon name={sync.status.tone === 'ok' ? 'link2' : 'warn'} size={12} />{#if sync.link.conflicts}<span class="tnum">{sync.link.conflicts}</span>{/if}
          </span>
        {/if}
        {#if r.total}<span class="count tnum" aria-hidden="true">{r.total}</span>{/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .folders { margin: 2px 0 8px 12px; }
  .head { display: flex; align-items: center; gap: 2px; padding: 4px 4px 2px 10px; }
  .label { font-size: var(--fs-micro); font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--side-text-2); }
  .icon-btn {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--side-text-2);
    cursor: pointer;
  }
  .icon-btn:hover { background: var(--side-hover); color: var(--side-text); }
  /* The « … » is `Menu`'s button, in the page's colours otherwise: nearly invisible here (#1264). */
  .head :global(.menu > .btn) { color: var(--side-text-2); }
  .head :global(.menu > .btn:hover:not(:disabled)), .head :global(.menu > .btn[aria-expanded='true']) { background: var(--side-hover); color: var(--side-text); }
  .icon-btn:focus-visible, .head :global(.menu > .btn:focus-visible) { outline: 2px solid var(--side-accent); outline-offset: -2px; }
  .tree { list-style: none; margin: 0; padding: 0; }
  .node {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 27px;
    padding: 0 8px 0 calc(4px + (var(--level) - 1) * 14px);
    border-radius: 7px;
    color: var(--side-text-2);
    font-size: 12.5px;
    cursor: pointer;
    user-select: none;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .node:hover { background: var(--side-hover); color: var(--side-text); }
  .node.sel { background: var(--side-active, var(--side-hover)); color: var(--side-text); font-weight: 500; }
  .node.drop { box-shadow: inset 0 0 0 1.5px var(--accent); background: var(--side-hover); }
  .node:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  .twisty { display: inline-grid; place-items: center; width: 14px; height: 14px; flex: none; transition: transform var(--t-fast) var(--ease); }
  .twisty.open { transform: rotate(90deg); }
  .twisty.none { visibility: hidden; }
  .count { font-size: var(--fs-micro); color: var(--side-text-2); }
  /* The sidebar is dark in every theme: bright amber and red, 3:1 or more on it (WCAG 1.4.11). */
  .sync { display: inline-flex; align-items: center; gap: 2px; flex: none; font-size: var(--fs-micro); color: var(--side-text-2); }
  .sync.warn { color: #f2b45a; }
  .sync.error { color: #ff9c94; }
</style>
