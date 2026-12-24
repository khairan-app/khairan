// A reminder that was touched opens « Avant » with its meeting chosen, also when the touch started the app.
import { beforeEach, expect, it, vi } from 'vitest';
import type { UpcomingEvent } from '../../lib/types';

const event = { id: 'e1', title: 'Atelier Brindille', start: '2026-12-24T22:20:00+01:00', meeting_id: null } as unknown as UpcomingEvent;
const phone = vi.hoisted(() => ({ read: 0, events: [] as unknown[] }));
vi.mock('../../lib/api', () => ({
  api: {
    liveState: () => Promise.resolve({ meeting: null }),
    upcoming: () => Promise.resolve({ planned: [], events: phone.events }),
  },
}));
vi.mock('../native', () => ({
  onOpened: () => () => {},
  takeOpened: () => Promise.resolve({ meeting: 'e1', reminder: true }),
}));
vi.mock('../phoneCalendar.svelte', () => ({
  refreshCalendar: () => {
    phone.read++;
    phone.events = [event];
    return Promise.resolve();
  },
}));
vi.mock('../recording.svelte', () => ({ rec: { open: false } }));

import { sheets } from '../sheets.svelte';
import { followTouched } from '../touched';

beforeEach(() => {
  sheets.record = null;
  phone.read = 0;
});

it('reads the calendar first when the app has just started and does not know the meeting', async () => {
  phone.events = [];
  followTouched();
  await vi.waitFor(() => expect(sheets.record).toEqual({ event }));
  expect(phone.read).toBe(1);
});

it('does not read it again when the meeting is known', async () => {
  phone.events = [event];
  followTouched();
  await vi.waitFor(() => expect(sheets.record).toEqual({ event }));
  expect(phone.read).toBe(0);
});
