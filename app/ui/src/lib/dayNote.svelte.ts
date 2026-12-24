// The note of the day (#1178): which note the home screen's capture field fills and the lines it
// sends, one after the other; then the days, for the « Notes » list and the bar above a note.
import { locale } from './i18n.svelte';
import { isoDate } from './format';
import { msUntilMidnight } from './today';
import { api } from './api';
import { restoreHomeDraft } from './homeDraft.svelte';
import { toastError } from './ui.svelte';
import type { DayNote } from './types';

/** `day`: the field adds a line to today's note. `new`: it writes a note of its own. */
export type CaptureChoice = 'day' | 'new';

const KEY = 'khairan.home.capture';

/** The last choice made on this computer, « Note du jour » at first. */
export function savedCaptureChoice(): CaptureChoice {
  try {
    return localStorage.getItem(KEY) === 'new' ? 'new' : 'day';
  } catch {
    return 'day'; // Storage unavailable.
  }
}

export function saveCaptureChoice(choice: CaptureChoice): void {
  try {
    localStorage.setItem(KEY, choice);
  } catch {
    // Storage unavailable: the choice lasts as long as the screen.
  }
}

/** The `writeId`s of the lines sent from here: the card comes with the answer, their events are not read back. */
const sent = new Set<number>();
export const isOwnLine = (writeId: number | null): boolean => writeId !== null && sent.has(writeId);

/** The line being sent, and those after it: a second one never reaches the core before the first. */
let last: Promise<unknown> = Promise.resolve();

/**
 * Adds `text` to today's note, after the lines already on their way, and gives the card that shows
 * it. A refused line goes back to the field, and gives `null`.
 */
export function sendDayLine(text: string): Promise<DayNote | null> {
  const writeId = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
  sent.add(writeId);
  if (sent.size > 16) sent.delete(sent.values().next().value as number);
  const card = last
    .then(() => api.addDayNoteLine(text, writeId))
    .catch((err: unknown) => {
      restoreHomeDraft(text);
      toastError(err);
      return null;
    });
  last = card;
  return card;
}

// --- The days ---

/** The local date of a note's `day` (`YYYY-MM-DD`): read as a date, not as an instant. */
function dayDate(day: string): Date {
  const [y, m, d] = day.split('-').map(Number);
  return new Date(y, m - 1, d);
}

/** « lundi 14 décembre », with the year when it is not `today`'s. */
export function dayName(day: string, today: string): string {
  const year = day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric';
  return new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long', year }).format(dayDate(day)).replace(',', '');
}

/** « 14 décembre », with the year when it is not `today`'s. */
export function shortDayName(day: string, today: string): string {
  const year = day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric';
  return new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'long', year }).format(dayDate(day));
}

/** « décembre 2026 », the heading of a month of notes. */
export const monthName = (day: string) => new Intl.DateTimeFormat(locale(), { month: 'long', year: 'numeric' }).format(dayDate(day));

/** The day before `day`, or after it (`by`: days). */
export function addDays(day: string, by: number): string {
  const d = dayDate(day);
  d.setDate(d.getDate() + by);
  return isoDate(d);
}

/**
 * Today's date, which follows midnight, and the return to the window after a sleep that delayed
 * the timer. Call during a component's setup: the timer goes with it.
 */
export function useToday(): { readonly day: string } {
  let day = $state(isoDate(new Date()));
  $effect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const arm = () => {
      clearTimeout(timer);
      day = isoDate(new Date());
      timer = setTimeout(arm, msUntilMidnight(new Date()) + 50);
    };
    arm();
    window.addEventListener('focus', arm);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('focus', arm);
    };
  });
  return {
    get day() {
      return day;
    },
  };
}
