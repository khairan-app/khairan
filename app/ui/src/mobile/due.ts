// The due date of an action, as the phone says it, and the groups of the Actions list.
import { calendarDate, isoDate, shortDate } from '../lib/format';
import { isOverdue } from '../lib/group';
import { locale, t } from '../lib/i18n.svelte';
import type { Action } from '../lib/types';
import { today } from './clock.svelte';

const DAY_MS = 86_400_000;
const ISO = /^\d{4}-\d{2}-\d{2}/;

/** Days from today to an ISO date; `null` for a due date written as it was said (« vendredi »). */
export function daysUntil(due: string | null, from = today()): number | null {
  if (!due || !ISO.test(due)) return null;
  const at = calendarDate(due.slice(0, 10)).getTime();
  const midnight = new Date(from.getFullYear(), from.getMonth(), from.getDate()).getTime();
  return Number.isNaN(at) ? null : Math.round((at - midnight) / DAY_MS);
}

/** « lundi », « hier », « aujourd’hui », « 12 févr. », or the words as they were said. */
export function dueWord(due: string, from = today()): string {
  const days = daysUntil(due, from);
  if (days === null) return due;
  if (days === -1) return t('hier');
  if (days === 0) return t('aujourd’hui');
  if (days === 1) return t('demain');
  if (Math.abs(days) < 7) return new Intl.DateTimeFormat(locale(), { weekday: 'long' }).format(calendarDate(due.slice(0, 10)));
  return shortDate(due.slice(0, 10));
}

/** « Vendredi 22 janvier », for the action's own page. */
export function dueDay(due: string): string {
  if (daysUntil(due) === null) return due;
  const day = new Intl.DateTimeFormat(locale(), { weekday: 'long', day: 'numeric', month: 'long' }).format(calendarDate(due.slice(0, 10)));
  return day.charAt(0).toUpperCase() + day.slice(1);
}

export type DueGroup = { key: 'late' | 'week' | 'other' | 'none'; name: string; items: Action[] };

/** « En retard », « Cette semaine » (the seven days to come), « Autres dates » and « Sans date », each in order of date. */
export function groupByDue(actions: readonly Action[], from = today()): DueGroup[] {
  const groups: DueGroup[] = [
    { key: 'late', name: t('En retard'), items: [] },
    { key: 'week', name: t('Cette semaine'), items: [] },
    { key: 'other', name: t('Autres dates'), items: [] },
    { key: 'none', name: t('Sans date'), items: [] },
  ];
  for (const a of actions) {
    const days = daysUntil(a.due, from);
    const i = isOverdue(a, from) ? 0 : !a.due ? 3 : days !== null && Math.abs(days) < 7 ? 1 : 2;
    groups[i].items.push(a);
  }
  for (const g of groups) if (g.key !== 'none') g.items.sort((a, b) => (a.due! < b.due! ? -1 : a.due! > b.due! ? 1 : 0));
  return groups.filter((g) => g.items.length);
}

/** The dates offered at once for an action: today, tomorrow and the next Monday. */
export function dueChoices(from = today()): { label: string; due: string }[] {
  const plus = (n: number) => isoDate(new Date(from.getFullYear(), from.getMonth(), from.getDate() + n));
  const toMonday = (8 - from.getDay()) % 7 || 7;
  return [
    { label: t('Aujourd’hui'), due: plus(0) },
    { label: t('Demain'), due: plus(1) },
    // On a Sunday, tomorrow is Monday: said once.
    ...(toMonday === 1 ? [] : [{ label: t('Lundi'), due: plus(toMonday) }]),
  ];
}
