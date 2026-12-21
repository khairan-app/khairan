// « Nouvelle note » (the sidebar, the Notes page, ⌘N): a new, empty note every time. On
// `/notes/new` already, the address does not change, so no route change would start a new editor:
// the Notes page watches `newNote.asked` instead, and the note being written there is saved (or
// created) by its editor as it leaves (#1089).
import { navigate, router } from './router.svelte';

export const newNote = $state({ asked: 0 });

/** Whether the page shown is a new note outside any project or folder (`/notes/new` without `?project=` nor `?folder=`). */
const onNewNote = () => router.route.path === '/notes/new' && !router.route.query.project && !router.route.query.folder;

/** Opens a new note: a fresh editor when a new note is already shown, `/notes/new` otherwise. */
export function openNewNote(): void {
  if (onNewNote()) newNote.asked++;
  else navigate('/notes/new');
}

/** A « Nouvelle note » link (`href="#/notes/new"`) clicked: as [`openNewNote`] on `/notes/new`. */
export function newNoteClick(e: MouseEvent): void {
  if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || !onNewNote()) return;
  e.preventDefault();
  newNote.asked++;
}
