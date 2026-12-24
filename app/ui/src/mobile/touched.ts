// What a notification opens once touched, on the phone or on a wrist. It starts nothing: « Avant » is shown before a
// meeting, and only its button records.
import { api } from '../lib/api';
import { onOpened, takeOpened } from './native';
import { push } from './nav.svelte';
import { rec } from './recording.svelte';
import { sheets } from './sheets.svelte';

async function show(): Promise<void> {
  const touched = await takeOpened();
  if (!touched) return;
  const live = (await api.liveState()).meeting;
  if (live && (touched.reminder || live.id === touched.meeting)) {
    rec.open = true;
    return;
  }
  if (!touched.reminder) return push({ kind: 'meeting', id: touched.meeting });
  // The reminder names a planned meeting or a line of the calendar, which may have been planned since.
  const { planned, events } = await api.upcoming(1);
  const event = events.find((e) => e.id === touched.meeting);
  const meeting = planned.find((m) => m.id === (event?.meeting_id ?? touched.meeting));
  sheets.record = meeting ? { meeting } : event ? { event } : {};
}

/** Opens what was touched before the page was there, then what is touched later. */
export function followTouched(): () => void {
  const look = () => void show().catch(() => {});
  look();
  return onOpened(look);
}
