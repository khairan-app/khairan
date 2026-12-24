// Whether what is on screen is confidential: the system's picture of the app, in its list of open apps, then shows
// nothing of it (`hideInSwitcher`).
import { memoFolders, notesPlace } from '../lib/memoFolders.svelte';
import { projects } from '../lib/projects.svelte';
import { nav, topEntry } from './nav.svelte';

const pages = $state<Record<number, boolean>>({});

/** Said by a page of the pile (its `entry.key`) while it is being made. */
export function secretPage(key: number, is: () => boolean): void {
  $effect(() => {
    pages[key] = is();
  });
  $effect(() => () => {
    delete pages[key];
  });
}

export const isSecretProject = (id: number | null | undefined): boolean => id != null && !!projects.list.find((p) => p.id === id)?.confidential;

/** The page on top, or the list of a tab when it shows one confidential project. */
export function secretShown(): boolean {
  const top = topEntry();
  if (top) return !!pages[top.key];
  if (nav.tab === 'meetings') return isSecretProject(nav.meetingsProject);
  if (nav.tab !== 'notes') return false;
  if (notesPlace.folder !== null) return isSecretProject(memoFolders.tree.folders.find((f) => f.id === notesPlace.folder)?.project_id);
  return isSecretProject(Number(notesPlace.project));
}
