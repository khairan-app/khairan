// Meetings the user hid from the home screen's « Sans compte rendu » (#1292), kept in
// `localStorage` (as `firstDay.ts`). Only those: a later meeting shows the block again.

export const HIDDEN_SUMMARIES_KEY = 'steno.home.summaryMissing.hidden';
/** The block only looks at the last seven days: older ids are of no use. */
const KEPT = 100;

export function hiddenSummaries(): Set<string> {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(HIDDEN_SUMMARIES_KEY) ?? '[]');
    return new Set(Array.isArray(ids) ? ids.filter((id) => typeof id === 'string') : []);
  } catch {
    return new Set();
  }
}

/** Hides these meetings too, and returns every hidden one. */
export function hideSummaries(ids: string[]): Set<string> {
  const all = [...hiddenSummaries(), ...ids].slice(-KEPT);
  try {
    localStorage.setItem(HIDDEN_SUMMARIES_KEY, JSON.stringify(all));
  } catch {
    // Storage unavailable: hidden while the screen is open.
  }
  return new Set(all);
}

/** « Tout supprimer »: a meeting id holds the date and the title of its meeting. */
export function clearHiddenSummaries(): void {
  try {
    localStorage.removeItem(HIDDEN_SUMMARIES_KEY);
  } catch {
    // Storage unavailable: nothing was kept.
  }
}
