// The app is quitting (⌘Q, the menu bar's « Quitter Khairan », a restart after an update): the main
// window writes what was typed in its open notes (and the home's draft) at once, then tells the
// app, which waits for that answer, a short while at most, before it exits (#1124).
import { api, onEvent } from './api';
import { saveOpenNotes } from './memos';
import { flushHomeDraft } from './homeDraft.svelte';

export function initSaveOnQuit(): () => void {
  return onEvent('steno://quitting', () => {
    // The home's draft is kept locally, not in a note: written now, in case it waits for its delay.
    flushHomeDraft();
    // A failed write was already shown; the app is told either way, so that it does not wait for nothing.
    void saveOpenNotes().finally(() => api.notesSaved().catch(() => {}));
  });
}
