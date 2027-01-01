// « Tout supprimer »: what the pages keep by themselves (`localStorage`) goes with the data: the texts being typed, and the meetings
// remembered here and there, whose ids hold their dates and titles. Done as soon as the core says that its data is gone, and not
// once the command has answered: its answer is an error when something else stays there, as what WebView2 remembers.
import { api, onEvent } from './api';
import { DISMISSED_KEY, forgetDismissed } from './consentReminder.svelte';
import { CAPTURE_DRAFT_KEY, forgetCaptureDraft } from './draft';
import { HOME_DRAFT_KEY, clearHomeDraft } from './homeDraft.svelte';
import { OPENED_KEY, clearOpened } from './opened.svelte';
import { HIDDEN_SUMMARIES_KEY, clearHiddenSummaries } from './summaryMissing';

/** What goes with the data, by its name, and how it is forgotten. The rest is how the user likes their screens: it stays. */
const WITH_THE_DATA: Record<string, () => void> = {
  [OPENED_KEY]: clearOpened,
  [HIDDEN_SUMMARIES_KEY]: clearHiddenSummaries,
  [DISMISSED_KEY]: forgetDismissed,
  [HOME_DRAFT_KEY]: clearHomeDraft,
  // The capture window, whose draft it is, may not exist.
  [CAPTURE_DRAFT_KEY]: forgetCaptureDraft,
};

function forgetWithTheData(): void {
  for (const forget of Object.values(WITH_THE_DATA)) forget();
}

/** What is not the user's data, as it was when everything was last deleted. */
let stays: [string, string][] = [];

/** Listens from now on, in the main window; the quick capture window forgets its own draft (`Capture.svelte`). */
export function initDataDeleted(): () => void {
  const stop = onEvent('steno://data-deleted', forgetWithTheData);
  // The engine says so once it has erased the whole: that may be after the app has stopped waiting for it.
  const erased = (e: StorageEvent) => {
    if (e.key === null) putBack();
  };
  window.addEventListener('storage', erased);
  return () => {
    stop();
    window.removeEventListener('storage', erased);
  };
}

/**
 * Deletes everything. On Windows the app then has the engine of the pages erase the whole of `localStorage` (`engine_memory.rs`),
 * since a draft that a page removes stays in the engine's own file. What is not the user's data is put back.
 */
export async function deleteEverything(): Promise<void> {
  stays = choices();
  try {
    await api.deleteAllData();
    // The event may not have come: a browser loses those of `khairan serve` while it is not connected.
    forgetWithTheData();
  } finally {
    putBack();
  }
}

function choices(): [string, string][] {
  try {
    return Object.entries<string>(localStorage).filter(([key]) => !(key in WITH_THE_DATA));
  } catch {
    return []; // Storage unavailable: nothing was kept.
  }
}

function putBack(): void {
  try {
    for (const [key, choice] of stays) if (localStorage.getItem(key) === null) localStorage.setItem(key, choice);
  } catch {
    // Storage unavailable: the screens are as on the first day.
  }
}
