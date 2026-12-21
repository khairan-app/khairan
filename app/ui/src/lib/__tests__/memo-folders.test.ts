// Note folders (#1221): the helpers the sidebar tree, the Notes list and the editor share.
import { describe, expect, it } from 'vitest';
import { childFolders, folderPath, placeOf, placeOptions, rootProjects, subtreeIds, treeRows } from '../memoFolders';
import type { MemoFolder, MemoFolderTree, ProjectSummary } from '../types';

const folder = (id: number, name: string, parent: number | null, project: number | null, position = 0, total = 0): MemoFolder => ({
  id, parent_id: parent, project_id: project, name, position, created_at: '2026-12-01T09:00:00+01:00', notes: total, total,
});
const project = (id: number, name: string, archived = false): ProjectSummary => ({
  id, name, context: '', template: null, archived, created_at: '2026-12-01T09:00:00+01:00', updated_at: null,
  meeting_count: 0, open_actions: 0, last_meeting_at: null, next_meeting_at: null,
});
// « Sans projet »: Lectures › Romans › Polars, Idées; Cygne: Suivi; Archive (archived): Vieux.
const tree: MemoFolderTree = {
  folders: [
    folder(3, 'Polars', 2, null, 0, 1),
    folder(1, 'Lectures', null, null, 0, 4),
    folder(2, 'Romans', 1, null, 0, 3),
    folder(4, 'Idées', null, null, 1, 0),
    folder(5, 'Suivi', null, 10, 0, 2),
    folder(6, 'Vieux', null, 30, 0, 0),
  ],
  roots: [
    { project_id: null, notes: 1, total: 5 },
    { project_id: 10, notes: 0, total: 2 },
  ],
};
const projects = [project(20, 'Brindille'), project(10, 'Cygne'), project(30, 'Archive', true), project(40, 'Ancien', true)];

describe('memo folders', () => {
  it('orders children by position and walks a sub-tree', () => {
    expect(childFolders(tree.folders, null, null).map((f) => f.name)).toEqual(['Lectures', 'Idées']);
    expect(childFolders(tree.folders, 1, null).map((f) => f.name)).toEqual(['Romans']);
    expect([...subtreeIds(tree.folders, 1)].sort()).toEqual([1, 2, 3]);
    expect([...subtreeIds(tree.folders, 4)]).toEqual([4]);
    expect(folderPath(tree.folders, 3)).toEqual(['Lectures', 'Romans', 'Polars']);
    expect(folderPath(tree.folders, 99)).toEqual([]);
  });

  it('shows « Sans projet » first, active projects by name, an archived one only while it holds something', () => {
    expect(rootProjects(tree, projects).map((p) => p?.name ?? null)).toEqual([null, 'Archive', 'Brindille', 'Cygne']);
  });

  it('lists the rows of the expanded nodes only, with their levels and parents', () => {
    const closed = treeRows(tree, projects, new Set());
    expect(closed.map((r) => [r.key, r.level, r.hasChildren, r.total])).toEqual([
      ['p:none', 1, true, 5],
      ['p:30', 1, true, 0],
      ['p:20', 1, false, 0],
      ['p:10', 1, true, 2],
    ]);
    const open = treeRows(tree, projects, new Set(['p:none', 'f:1', 'f:2']));
    expect(open.slice(0, 5).map((r) => [r.label, r.level, r.parentKey])).toEqual([
      [null, 1, null],
      ['Lectures', 2, 'p:none'],
      ['Romans', 3, 'f:1'],
      ['Polars', 4, 'f:2'],
      ['Idées', 2, 'p:none'],
    ]);
  });

  it('offers every destination but the folder moved and its sub-folders, archived projects aside', () => {
    const all = placeOptions(tree, projects);
    expect(all.map((o) => [o.value, o.depth])).toEqual([
      ['p:none', 0], ['f:1', 1], ['f:2', 2], ['f:3', 3], ['f:4', 1],
      ['p:20', 0],
      ['p:10', 0], ['f:5', 1],
    ]);
    expect(placeOptions(tree, projects, 2).map((o) => o.value)).not.toContain('f:3');
    expect(placeOptions(tree, projects, 2).map((o) => o.value)).toContain('f:1');
    // Where the item already is stays offered, even in an archived project.
    expect(placeOptions(tree, projects, null, 30).map((o) => o.value)).toContain('f:6');
    expect(placeOf('f:5', tree)).toEqual({ projectId: 10, folderId: 5 });
    expect(placeOf('p:none', tree)).toEqual({ projectId: null, folderId: null });
    expect(placeOf('p:20', tree)).toEqual({ projectId: 20, folderId: null });
    expect(placeOf('f:99', tree)).toBeNull();
    expect(placeOf('x', tree)).toBeNull();
  });

  it('builds the rows of 2,000 folders quickly', () => {
    const many: MemoFolder[] = [];
    for (let i = 1; i <= 2000; i++) many.push(folder(i, `Dossier ${i}`, i > 20 ? ((i - 1) % 20) + 1 : null, null, i));
    const big: MemoFolderTree = { folders: many, roots: [{ project_id: null, notes: 0, total: 0 }] };
    const keys = new Set(['p:none', ...many.map((f) => `f:${f.id}`)]);
    const start = performance.now();
    const rows = treeRows(big, [], keys);
    placeOptions(big, []);
    expect(rows).toHaveLength(2001);
    expect(performance.now() - start).toBeLessThan(200);
  });
});
