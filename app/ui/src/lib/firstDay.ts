// The home screen's start card (#1317), shown while there is no note and no meeting. The user can
// hide it for good: kept in `localStorage`, which outlives the window (as `liveBanners.ts`).

const KEY = 'steno.home.firstDay.hidden';

export function firstDayHidden(): boolean {
  try {
    return localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

export function hideFirstDay(): void {
  try {
    localStorage.setItem(KEY, '1');
  } catch {
    // Storage unavailable: hidden while the screen is open.
  }
}
