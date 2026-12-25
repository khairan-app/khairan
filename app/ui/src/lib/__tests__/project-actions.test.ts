import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { projectMenu, renameProject, setArchived } from '../projectActions';
import type { ProjectDetail, ProjectSummary } from '../types';
import { dialogs, toasts } from '../ui.svelte';

const project = (p: Partial<ProjectSummary> = {}): ProjectSummary => ({
  id: 1, name: 'Nova', context: 'Bascule en mars.', template: 'daily', language: 'en', archived: false, created_at: '2026-11-01T10:00:00+01:00', updated_at: null,
  meeting_count: 2, open_actions: 0, last_meeting_at: null, next_meeting_at: null, ...p,
});
const menu = (p: ProjectSummary, ondelete = () => {}) => projectMenu(p, { select: { selected: false, toggle: () => {} }, ondelete });

beforeEach(() => {
  toasts.list = [];
  dialogs.current = null;
});
afterEach(() => vi.restoreAllMocks());

describe('projectMenu', () => {
  it('lists the project’s actions in order', () => {
    expect(menu(project()).map((i) => i.label)).toEqual(['Ouvrir', 'Sélectionner', 'Renommer…', 'Archiver', 'Exporter en Markdown', 'Supprimer…']);
    expect(menu(project({ archived: true })).map((i) => i.label)).toContain('Désarchiver');
  });
  it('leaves the deletion to the list’s window, which asks about the meetings', () => {
    const ondelete = vi.fn();
    void menu(project(), ondelete).at(-1)!.action();
    expect(ondelete).toHaveBeenCalledOnce();
  });
});

describe('renameProject', () => {
  async function rename(typed: string | false) {
    const save = vi.spyOn(api, 'updateProject').mockResolvedValue({} as ProjectDetail);
    const done = renameProject(project());
    const d = dialogs.current!;
    dialogs.current = null;
    d.resolve(typed);
    await done;
    return save;
  }
  it('leaves the base context alone, and keeps the format and the language', async () => {
    expect(await rename(' Cygne ')).toHaveBeenCalledExactlyOnceWith(1, 'Cygne', null, 'daily', 'en');
  });
  it('saves nothing for a blank, unchanged or cancelled name', async () => {
    expect(await rename('  ')).not.toHaveBeenCalled();
    expect(await rename('Nova')).not.toHaveBeenCalled();
    expect(await rename(false)).not.toHaveBeenCalled();
  });
});

describe('setArchived', () => {
  it('says what archiving changes, and the error when it fails', async () => {
    const save = vi.spyOn(api, 'setProjectArchived').mockResolvedValue(null);
    expect(await setArchived(project(), true)).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith(1, true);
    expect(toasts.list[0].text).toContain('Projet archivé');
    save.mockRejectedValue(new Error('projet introuvable'));
    expect(await setArchived(project(), true)).toBe(false);
    expect(toasts.list.at(-1)!.kind).toBe('err');
  });
});
