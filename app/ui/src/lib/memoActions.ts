// What a right-click on a note offers (Notes list, « Récents »): the actions, and the entries of the
// menu. A change reaches the lists through `steno://memos`, like any other.
import { api } from './api';
import { attachToPlannedMeeting } from './attachToMeeting';
import type { MenuItem } from './components/Menu.svelte';
import { selectItem, type RowSelect } from './contextMenu.svelte';
import { i18n, t } from './i18n.svelte';
import { announceMemoDeletion } from './memoDeletion';
import { folderKey, placeOf, placeOptions, rootKey } from './memoFolders';
import { memoFolders } from './memoFolders.svelte';
import { memoListLabel } from './memos';
import { projects } from './projects.svelte';
import { navigate, parseHash } from './router.svelte';
import type { MemoSummary } from './types';
import { promptDialog, selectDialog, toastError } from './ui.svelte';

/** Asks for a new title. An empty one is a choice: the lists then show the note's first line. */
export async function renameMemo(m: MemoSummary): Promise<void> {
  const title = await promptDialog({
    title: t('Renommer la note'),
    label: t('Titre de la note'),
    value: m.title,
    // What the lists will name it once its title is emptied, not the title it has.
    placeholder: memoListLabel({ ...m, title: '' }, i18n.lang),
    confirm: t('Renommer'),
  });
  if (title === null || title.trim() === m.title.trim()) return;
  try {
    await api.updateMemo(m.id, { title: title.trim() });
  } catch (e) {
    toastError(e);
  }
}

async function togglePin(m: MemoSummary) {
  try {
    await api.setMemoPinned(m.id, !m.pinned_at);
  } catch (e) {
    toastError(e);
  }
}

async function duplicate(m: MemoSummary) {
  try {
    const copy = await api.duplicateMemo(m.id);
    navigate(`/notes/${copy.id}`);
  } catch (e) {
    toastError(e);
  }
}

/** « Déplacer vers… » (#1221): a folder, or a project's root. */
async function move(m: MemoSummary) {
  const options = placeOptions(memoFolders.tree, projects.list, null, m.project_id).map((o) => ({
    value: o.value,
    label: `${'\u00a0\u00a0\u00a0'.repeat(o.depth)}${o.label ?? t('Sans projet')}`,
  }));
  const value = await selectDialog({
    title: t('Déplacer la note'),
    message: m.confidential ? undefined : t('Dans un projet confidentiel, la note devient confidentielle et le reste.'),
    label: t('Destination'),
    options,
    value: m.folder_id != null ? folderKey(m.folder_id) : rootKey(m.project_id),
    confirm: t('Déplacer'),
  });
  const to = value ? placeOf(value, memoFolders.tree) : null;
  if (!to) return;
  try {
    await api.moveMemo(m.id, to.folderId !== null ? { folderId: to.folderId } : { projectId: to.projectId });
  } catch (e) {
    toastError(e);
  }
}

/**
 * The note the address opens. A link just clicked changes it before the route follows (on
 * `hashchange`): a deletion answered in between must not close what the user has just opened.
 */
export function openNoteId(): number | null {
  const [section, id] = parseHash(location.hash).parts;
  return section === 'notes' && /^\d+$/.test(id ?? '') ? Number(id) : null;
}

async function trash(m: MemoSummary, onTrashChange?: () => void) {
  try {
    const outcome = await api.deleteMemo(m.id);
    // The note shown has gone.
    if (openNoteId() === m.id) navigate('/notes');
    onTrashChange?.();
    announceMemoDeletion(outcome, () => {
      void api
        .restoreMemo(m.id)
        .then(() => {
          onTrashChange?.();
          navigate(`/notes/${m.id}`);
        })
        .catch(toastError);
    });
  } catch (e) {
    toastError(e);
  }
}

/** The menu of one note. `select`: where rows can be checked. `onTrashChange`: after its deletion, and its undo. */
export function memoMenu(m: MemoSummary, o: { select?: RowSelect; onTrashChange?: () => void } = {}): MenuItem[] {
  return [
    { label: t('Ouvrir'), icon: 'notes', action: () => navigate(`/notes/${m.id}`) },
    ...(o.select ? [selectItem(o.select)] : []),
    { label: t('Renommer…'), icon: 'pencil', action: () => renameMemo(m), separatorBefore: true },
    { label: m.pinned_at ? t('Désépingler') : t('Épingler'), icon: 'pin', action: () => togglePin(m) },
    { label: t('Dupliquer'), icon: 'copy', action: () => duplicate(m) },
    { label: t('Déplacer vers…'), icon: 'folder', action: () => move(m) },
    { label: t('Associer à une réunion prévue…'), icon: 'calendar', action: () => attachToPlannedMeeting(m) },
    { label: t('Supprimer'), icon: 'trash', action: () => trash(m, o.onTrashChange), separatorBefore: true, danger: true },
  ];
}
