// « Tout supprimer »: what the pages keep by themselves (`localStorage`) goes with the data: the texts being typed, and the meetings
// remembered here and there, whose ids hold their dates and titles. Done as soon as the core says that its data is gone, and not
// once the command has answered: its answer is an error when something else stays there, as what WebView2 remembers.
import { onEvent } from './api';
import { forgetDismissed } from './consentReminder.svelte';
import { forgetCaptureDraft } from './draft';
import { clearHomeDraft } from './homeDraft.svelte';
import { clearOpened } from './opened.svelte';
import { clearHiddenSummaries } from './summaryMissing';

/** Listens from now on, in the main window; the quick capture window forgets its own draft (`Capture.svelte`). */
export function initDataDeleted(): () => void {
  return onEvent('steno://data-deleted', () => {
    clearOpened();
    clearHiddenSummaries();
    forgetDismissed();
    clearHomeDraft();
    // The capture window may not exist.
    forgetCaptureDraft();
  });
}
