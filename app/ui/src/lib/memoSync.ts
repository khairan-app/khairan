// Links between the notes tree and folders on disk (#1245): pure helpers over `list_memo_sync_links`,
// shared by the sidebar tree, its link dialog, the Notes list, the import dialog and Settings.
import { relDay } from './format';
import { t, tn } from './i18n.svelte';
import { folderPath, subtreeIds, type Place, type TreeRow } from './memoFolders';
import type { MemoFolder, MemoFolderTree, MemoSyncLink, ProjectSummary } from './types';

/** The link of exactly this place: a project root (`folderId` null) or a note folder. */
export function linkOf(links: MemoSyncLink[], place: Place): MemoSyncLink | null {
  if (place.folderId !== null) return links.find((l) => l.folder_id === place.folderId) ?? null;
  if (place.projectId === null) return null;
  return links.find((l) => l.folder_id === null && l.project_id === place.projectId) ?? null;
}

const rowPlace = (row: TreeRow): Place => ({ projectId: row.projectId, folderId: row.folder?.id ?? null });

/** The link of a tree row itself (project root ↔ `project_id`, folder ↔ `folder_id`). */
export function linkForRow(links: MemoSyncLink[], row: TreeRow): MemoSyncLink | null {
  return linkOf(links, rowPlace(row));
}

/** The link of a place above `place` (its project's root, or a folder it is in), not its own. */
export function linkAbove(links: MemoSyncLink[], place: Place, folders: MemoFolder[]): MemoSyncLink | null {
  if (place.folderId !== null) {
    const byId = new Map(folders.map((f) => [f.id, f]));
    let f = byId.get(place.folderId);
    for (let steps = 0; f && f.parent_id !== null && steps < 64; steps++) {
      const parent = f.parent_id;
      const l = links.find((x) => x.folder_id === parent);
      if (l) return l;
      f = byId.get(parent);
    }
    return linkOf(links, { projectId: place.projectId, folderId: null });
  }
  return null;
}

/** The link a row is under, not its own (a folder of a linked project, a sub-folder of a linked folder). */
export function insideLink(links: MemoSyncLink[], row: TreeRow, folders: MemoFolder[]): MemoSyncLink | null {
  return linkAbove(links, rowPlace(row), folders);
}

/** The link whose files hold the notes of `place`: its own, or one above it. */
export function coveringLink(links: MemoSyncLink[], place: Place, folders: MemoFolder[]): MemoSyncLink | null {
  return linkOf(links, place) ?? linkAbove(links, place, folders);
}

/** Whether a link lies under `place` (a folder of a project, a sub-folder of a folder), its own left out. */
export function containsLink(links: MemoSyncLink[], place: Place, folders: MemoFolder[]): boolean {
  const byId = new Map(folders.map((f) => [f.id, f]));
  if (place.folderId === null) {
    if (place.projectId === null) return false;
    return links.some((l) => l.folder_id !== null && byId.get(l.folder_id)?.project_id === place.projectId);
  }
  const under = subtreeIds(folders, place.folderId);
  under.delete(place.folderId);
  return links.some((l) => l.folder_id !== null && under.has(l.folder_id));
}

/**
 * Why `place` cannot be linked to a folder on disk, in the interface's language, or `null` when
 * it can (its own link aside). As the core refuses (`link_memo_folder`): « Sans projet » (no
 * root), a confidential or archived project, a place inside a linked one or holding one.
 */
export function linkBlocker(place: Place, links: MemoSyncLink[], folders: MemoFolder[], projects: ProjectSummary[]): string | null {
  if (place.folderId === null && place.projectId === null) {
    return t('« Sans projet » ne peut pas être synchronisé en entier : synchronisez plutôt un de ses dossiers.');
  }
  const project = place.projectId === null ? null : projects.find((p) => p.id === place.projectId);
  if (project?.confidential) return t('Un projet confidentiel ne peut pas être synchronisé.');
  if (project?.archived) return t('Ce projet est archivé.');
  if (linkAbove(links, place, folders)) return t('Il est dans un projet ou un dossier déjà synchronisé.');
  if (containsLink(links, place, folders)) return t('Il contient un dossier déjà synchronisé.');
  return null;
}

/** Whether a tree row can be linked (false for « Sans projet », a confidential project, a row inside or holding a link). */
export function canLink(row: TreeRow, links: MemoSyncLink[], folders: MemoFolder[], projects: ProjectSummary[]): boolean {
  return linkBlocker(rowPlace(row), links, folders, projects) === null;
}

export type SyncTone = 'ok' | 'warn' | 'error';

/** A link's state in one line (the badge's title, Settings), and how worrying it is. */
export function syncStatus(link: MemoSyncLink): { tone: SyncTone; text: string } {
  const dir = link.dir;
  if (link.waiting) return { tone: 'ok', text: t('En attente : vos appareils se synchronisent pour la première fois.') };
  switch (link.state) {
    case 'missing':
      return { tone: 'error', text: t('Dossier introuvable : {dir}', { dir }) };
    case 'paused_confidential':
      return { tone: 'warn', text: t('En pause : projet confidentiel') };
    case 'paused_deletions':
      return { tone: 'warn', text: tn(link.pending_deletions, 'En pause : {n} fichier a disparu', 'En pause : {n} fichiers ont disparu') };
    case 'paused_elsewhere':
      return link.kept_by === null
        ? { tone: 'warn', text: t('En pause : plus aucun ordinateur ne tient ce dossier à jour') }
        : { tone: 'ok', text: t('Tenu à jour par « {name} » : {dir}', { name: link.kept_by, dir }) };
    case 'syncing':
      return { tone: 'ok', text: t('Première synchronisation avec {dir}…', { dir }) };
  }
  const parts = [link.last_sync_at ? t('Synchronisé avec {dir} · {time}', { dir, time: relDay(link.last_sync_at) }) : t('Synchronisé avec {dir}', { dir })];
  if (link.last_error) parts.push(link.last_error);
  if (link.conflicts) parts.push(tn(link.conflicts, '{n} conflit', '{n} conflits'));
  if (link.file_errors.length) parts.push(tn(link.file_errors.length, '{n} fichier en erreur', '{n} fichiers en erreur'));
  if (link.pending_wikilinks) parts.push(tn(link.pending_wikilinks.notes, '{n} note cite un ancien nom', '{n} notes citent un ancien nom'));
  if (link.withheld) parts.push(tn(link.withheld, '{n} note confidentielle non écrite', '{n} notes confidentielles non écrites'));
  const tone: SyncTone = link.last_error ? 'error' : link.conflicts || link.file_errors.length || link.pending_wikilinks ? 'warn' : 'ok';
  return { tone, text: parts.join(' · ') };
}

/** A link's state in a word or two (Settings). */
export function syncWord(link: MemoSyncLink): string {
  const { tone } = syncStatus(link);
  if (tone !== 'ok') return tone === 'warn' ? t('À vérifier') : t('Erreur');
  if (link.waiting) return t('En pause');
  if (link.state === 'paused_elsewhere') return t('Sur un autre ordinateur');
  return link.state === 'syncing' ? t('Première synchronisation…') : t('À jour');
}

/** What a link keeps in step: its project, or the path of its note folder (« CYGNE › Lectures »). */
export function linkTargetLabel(link: MemoSyncLink, tree: MemoFolderTree, projects: ProjectSummary[]): string {
  if (link.folder_id !== null) {
    const f = tree.folders.find((x) => x.id === link.folder_id);
    const project = f?.project_id == null ? t('Sans projet') : (projects.find((p) => p.id === f.project_id)?.name ?? t('Projet'));
    const path = folderPath(tree.folders, link.folder_id);
    return path.length ? [project, ...path].join(' › ') : t('Dossier de notes');
  }
  return projects.find((p) => p.id === link.project_id)?.name ?? t('Projet');
}

/** A folder name free among the folders at `place` (`name`, then `name 2`, `name 3`…), compared as the core does, case aside. */
export function freeFolderName(name: string, place: Place, folders: MemoFolder[]): string {
  const taken = new Set(
    folders
      .filter((f) => (place.folderId !== null ? f.parent_id === place.folderId : f.parent_id === null && f.project_id === place.projectId))
      .map((f) => f.name.toLowerCase()),
  );
  const base = name.trim() || t('Dossier');
  if (!taken.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) {
    const candidate = `${base} ${i}`;
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
}
