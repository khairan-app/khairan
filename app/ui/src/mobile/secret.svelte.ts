// Whether what is on screen is confidential: the system's picture of the app, in its list of open apps, then shows
// nothing of it (`hideInSwitcher`).
import { memoFolders, notesPlace } from '../lib/memoFolders.svelte';
import { projects } from '../lib/projects.svelte';
import { nav, ROOT, viewOf } from './nav.svelte';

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

/** What is on screen, and what a phone that opens would show beside it. A tab's own list counts when it shows one confidential project. */
export function secretShown(): boolean {
  const seen = [viewOf(nav.tab), viewOf(nav.tab, true)].flatMap((v) => [v.list, v.page]);
  if (nav.piles[nav.tab].some((e, i) => seen.includes(i) && pages[e.key])) return true;
  if (!seen.includes(ROOT)) return false;
  if (nav.tab === 'meetings') return isSecretProject(nav.meetingsProject);
  if (nav.tab !== 'notes') return false;
  if (notesPlace.folder !== null) return isSecretProject(memoFolders.tree.folders.find((f) => f.id === notesPlace.folder)?.project_id);
  return isSecretProject(Number(notesPlace.project));
}
