// The groups of the lists: the day, then coarser as the past goes further.
import { dayLabel, relDay, shortDate, upcomingDay } from '../lib/format';
import { locale, t } from '../lib/i18n.svelte';
import { today } from './clock.svelte';
import { time } from './numbers';

const DAY_MS = 86_400_000;
const midnight = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
/** Days since `iso`, 0 for today. */
const daysAgo = (iso: string, now: Date) => Math.round((midnight(now) - midnight(new Date(iso))) / DAY_MS);

/** « Aujourd’hui », « Hier », « Mardi 12 janvier ». */
export function dayName(iso: string, now = today()): string {
  return daysAgo(iso, now) === 0 ? t('Aujourd’hui') : dayLabel(iso);
}

/** Notes are many: after two days by name, the week, then the month. */
export function period(iso: string, now = today()): string {
  const days = daysAgo(iso, now);
  if (days < 2) return dayName(iso, now);
  if (days < 7) return t('Ces sept derniers jours');
  const d = new Date(iso);
  const month = new Intl.DateTimeFormat(locale(), { month: 'long', ...(d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }) }).format(d);
  return month.charAt(0).toUpperCase() + month.slice(1);
}

/** The hour where the group gives the day, the date otherwise. */
export const whenIn = (iso: string, now = today()): string => (daysAgo(iso, now) < 2 ? time(iso) : shortDate(iso));
/** Where the group does not give the day (the pinned notes, a month), an hour is of today. */
export const whenAlone = (iso: string, now = today()): string => (daysAgo(iso, now) === 1 ? t('Hier') : whenIn(iso, now));

/** The words the computer uses too, said again when the day changes. */
const daily = (words: (iso: string) => string) => (iso: string): string => {
  void today();
  return words(iso);
};
export const nearDay = daily((iso) => (daysAgo(iso, today()) === 0 ? time(iso) : relDay(iso)));
export const comingDay = daily(upcomingDay);

/** Lines already sorted, cut where the name of their group changes. */
export function grouped<T>(items: readonly T[], name: (item: T) => string): { name: string; items: T[] }[] {
  const out: { name: string; items: T[] }[] = [];
  for (const item of items) {
    const n = name(item);
    const last = out.at(-1);
    if (last?.name === n) last.items.push(item);
    else out.push({ name: n, items: [item] });
  }
  return out;
}
