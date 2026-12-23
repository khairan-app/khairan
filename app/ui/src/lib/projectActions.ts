// What can be done to a project from its page or its row in the list, and the entries of its
// right-click menu. The lists follow `steno://meetings`, which the core sends when a project changes.
import { api } from './api';
import type { MenuItem } from './components/Menu.svelte';
import { selectItem, type RowSelect } from './contextMenu.svelte';
import { t } from './i18n.svelte';
import { navigate } from './router.svelte';
import type { Project, ProjectSummary } from './types';
import { downloadText, promptDialog, slug, toast, toastError } from './ui.svelte';

/** From the list. The project's page saves its name with its own queue (`ProjectDetail`). */
export async function renameProject(p: ProjectSummary): Promise<void> {
  const name = (await promptDialog({ title: t('Renommer le projet'), value: p.name, placeholder: t('Nom du projet') }))?.trim();
  if (!name || name === p.name) return;
  try {
    // No context: it may be being typed on the project's page.
    await api.updateProject(p.id, name, null, p.template, p.language ?? null);
  } catch (e) {
    toastError(e);
  }
}

export async function setArchived(p: Pick<Project, 'id'>, on: boolean): Promise<boolean> {
  try {
    await api.setProjectArchived(p.id, on);
    toast(on ? t('Projet archivé : ses réunions le gardent, il n’est plus proposé.') : t('Projet désarchivé.'));
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

export async function exportProjectMarkdown(p: Pick<Project, 'id' | 'name'>): Promise<void> {
  try {
    downloadText(`${slug(p.name, t('projet'))}.md`, await api.exportProjectMarkdown(p.id), 'text/markdown');
  } catch (e) {
    toastError(e);
  }
}

/** The menu of one project of the list. `ondelete`: opens the window that keeps or deletes its meetings. */
export function projectMenu(p: ProjectSummary, o: { select: RowSelect; ondelete: () => void }): MenuItem[] {
  return [
    { label: t('Ouvrir'), icon: 'project', action: () => navigate(`/projects/${p.id}`) },
    selectItem(o.select),
    { label: t('Renommer…'), icon: 'pencil', action: () => renameProject(p), separatorBefore: true },
    { label: p.archived ? t('Désarchiver') : t('Archiver'), icon: 'download', action: () => void setArchived(p, !p.archived) },
    { label: t('Exporter en Markdown'), icon: 'download', action: () => exportProjectMarkdown(p) },
    { label: t('Supprimer…'), icon: 'trash', action: o.ondelete, separatorBefore: true, danger: true },
  ];
}
