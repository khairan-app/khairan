// What time it is, once for the whole app: the pages stay open for days, and their words (« demain »,
// « Aujourd'hui », « En retard ») follow the day.
import { msUntilMidnight } from '../lib/today';

const midnightOf = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate());

let now = $state.raw(new Date());
let day = $state.raw(midnightOf(new Date()));

/** Now, to half a minute. */
export const thisMoment = (): Date => now;
/** Today, at midnight: what is drawn from it is drawn again when the day changes, and only then. */
export const today = (): Date => day;

/** Looks at the time. */
export function readClock(): Date {
  now = new Date();
  const d = midnightOf(now);
  if (d.getTime() !== day.getTime()) day = d;
  return now;
}

export function startClock(): void {
  const arm = () =>
    setTimeout(() => {
      readClock();
      arm();
    }, msUntilMidnight(new Date()) + 50);
  arm();
  // Also a change of time zone, or of the time itself.
  setInterval(readClock, 30_000);
  // No timer runs while the phone sleeps.
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && void readClock());
}
