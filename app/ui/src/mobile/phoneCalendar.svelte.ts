// The phone's calendar, read when the app starts and comes back; asked for on a tap only.
import { toastError } from '../lib/ui.svelte';
import { openAppSettings, readCalendar, type CalendarState } from './native';

export const calendarRead = $state<{ state: CalendarState; at: number }>({ state: 'unknown', at: 0 });

export async function refreshCalendar(ask = false): Promise<void> {
  try {
    const state = await readCalendar(ask);
    calendarRead.state = state;
    calendarRead.at++;
  } catch (e) {
    if (ask) toastError(e);
  }
}

/** « Afficher mon agenda »: the system asks once; refused, only its settings can change it. */
export async function showCalendar(): Promise<void> {
  if (calendarRead.state === 'denied') await openAppSettings().catch(toastError);
  else await refreshCalendar(true);
}
