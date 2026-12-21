// Note folders (#1221): one tree of projects (and « Sans projet ») holding nested folders. Pure
// helpers over `list_memo_folders`, shared by the sidebar tree, the Notes list and the editor.
import type { MemoFolder, MemoFolderTree, ProjectSummary } from './types';

/** Where a note or a folder goes: a folder, or the root of a project (`null`: no project). */
export type Place = { projectId: number | null; folderId: number | null };

/** A row of the sidebar tree: a project root (or « Sans projet ») or a folder. */
export type TreeRow = {
  key: string;
  kind: 'root' | 'folder';
  projectId: number | null;
  folder: MemoFolder | null;
  /** 1 for a root, 2 for a folder at a root, and so on (`aria-level`). */
  level: number;
  /** null for « Sans projet » (the caller translates it). */
  label: string | null;
  /** Active notes in it and under it. */
  total: number;
  hasChildren: boolean;
  parentKey: string | null;
};

export const rootKey = (projectId: number | null) => `p:${projectId ?? 'none'}`;
export const folderKey = (id: number) => `f:${id}`;

/** Each folder's children, and each root's folders, in their order: one pass over the list. */
export type ChildIndex = (parent: number | null, projectId: number | null) => MemoFolder[];
export function childIndex(folders: MemoFolder[]): ChildIndex {
  const map = new Map<string, MemoFolder[]>();
  for (const f of folders) {
    const k = f.parent_id === null ? rootKey(f.project_id) : folderKey(f.parent_id);
    const list = map.get(k);
    if (list) list.push(f);
    else map.set(k, [f]);
  }
  for (const list of map.values()) list.sort((a, b) => a.position - b.position || a.id - b.id);
  return (parent, projectId) => map.get(parent === null ? rootKey(projectId) : folderKey(parent)) ?? [];
}

/** The folders under `parent` (or at the root of `projectId` when `parent` is null), in their order. */
export function childFolders(folders: MemoFolder[], parent: number | null, projectId: number | null): MemoFolder[] {
  return childIndex(folders)(parent, projectId);
}

/** The folder `id` and every folder under it. */
export function subtreeIds(folders: MemoFolder[], id: number): Set<number> {
  const children = childIndex(folders);
  const out = new Set<number>([id]);
  const stack = [id];
  // `out` stops a cycle (never written by the core).
  while (stack.length) {
    for (const f of children(stack.pop()!, null)) {
      if (!out.has(f.id)) {
        out.add(f.id);
        stack.push(f.id);
      }
    }
  }
  return out;
}

/** The names from the root down to the folder `id` (empty for an unknown folder). */
export function folderPath(folders: MemoFolder[], id: number): string[] {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const names: string[] = [];
  for (let f = byId.get(id), steps = 0; f && steps < 64; f = f.parent_id === null ? undefined : byId.get(f.parent_id), steps++) {
    names.unshift(f.name);
  }
  return names;
}

/** The projects shown as roots: « Sans projet » first, then the active projects by name, and an
 *  archived one only while it still holds folders or notes. */
export function rootProjects(tree: MemoFolderTree, projects: ProjectSummary[]): (ProjectSummary | null)[] {
  const used = new Set<number>();
  for (const f of tree.folders) if (f.project_id !== null) used.add(f.project_id);
  for (const r of tree.roots) if (r.project_id !== null && r.total > 0) used.add(r.project_id);
  const shown = projects.filter((p) => !p.archived || used.has(p.id)).sort((a, b) => a.name.localeCompare(b.name));
  return [null, ...shown];
}

/** The rows the tree shows: every root, and the folders of each expanded node. */
export function treeRows(tree: MemoFolderTree, projects: ProjectSummary[], expanded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const totals = new Map(tree.roots.map((r) => [r.project_id, r.total]));
  const children = childIndex(tree.folders);
  const seen = new Set<number>();
  const walk = (parent: number | null, projectId: number | null, level: number, parentKey: string) => {
    for (const f of children(parent, projectId)) {
      if (seen.has(f.id)) continue;
      seen.add(f.id);
      const key = folderKey(f.id);
      const hasChildren = children(f.id, projectId).length > 0;
      rows.push({ key, kind: 'folder', projectId, folder: f, level, label: f.name, total: f.total, hasChildren, parentKey });
      if (hasChildren && expanded.has(key)) walk(f.id, projectId, level + 1, key);
    }
  };
  for (const p of rootProjects(tree, projects)) {
    const projectId = p?.id ?? null;
    const key = rootKey(projectId);
    const hasChildren = children(null, projectId).length > 0;
    rows.push({ key, kind: 'root', projectId, folder: null, level: 1, label: p?.name ?? null, total: totals.get(projectId) ?? 0, hasChildren, parentKey: null });
    if (hasChildren && expanded.has(key)) walk(null, projectId, 2, key);
  }
  return rows;
}

/** A destination of « Déplacer vers… »: a root or a folder, with its depth for the indent. */
export type PlaceOption = Place & { value: string; label: string | null; depth: number };

/**
 * Every place a note or a folder can go, roots first with their folders under them, depth first.
 * `exclude`: a folder that cannot be a destination with everything under it (a folder moved).
 * Archived projects are left out, unless `keep` is theirs (where the item already is).
 */
export function placeOptions(tree: MemoFolderTree, projects: ProjectSummary[], exclude: number | null = null, keep: number | null = null): PlaceOption[] {
  const out: PlaceOption[] = [];
  const skip = exclude === null ? new Set<number>() : subtreeIds(tree.folders, exclude);
  const children = childIndex(tree.folders);
  const walk = (parent: number | null, projectId: number | null, depth: number) => {
    for (const f of children(parent, projectId)) {
      if (skip.has(f.id)) continue;
      skip.add(f.id);
      out.push({ value: folderKey(f.id), projectId, folderId: f.id, label: f.name, depth });
      walk(f.id, projectId, depth + 1);
    }
  };
  for (const p of rootProjects(tree, projects)) {
    if (p?.archived && p.id !== keep) continue;
    const projectId = p?.id ?? null;
    out.push({ value: rootKey(projectId), projectId, folderId: null, label: p?.name ?? null, depth: 0 });
    walk(null, projectId, 1);
  }
  return out;
}

/** The place an option value names (`p:<id>`, `p:none` or `f:<id>`). */
export function placeOf(value: string, tree: MemoFolderTree): Place | null {
  const m = /^([pf]):(none|\d+)$/.exec(value);
  if (!m) return null;
  if (m[1] === 'p') return { projectId: m[2] === 'none' ? null : Number(m[2]), folderId: null };
  const f = tree.folders.find((x) => x.id === Number(m[2]));
  return f ? { projectId: f.project_id, folderId: f.id } : null;
}
