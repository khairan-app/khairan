import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { attachToPlannedMeeting, meetingChoices } from '../attachToMeeting';
import { api } from '../api';
import { dialogs, toasts } from '../ui.svelte';
import type { Meeting, Upcoming, UpcomingEvent } from '../types';

const HOUR = 3_600_000;
const at = (h: number) => new Date(Date.now() + h * HOUR).toISOString();
const planned = (id: string, title: string | null, started_at: string) => ({ id, title, started_at, status: 'planned' }) as Meeting;
const event = (id: string, title: string, start: string, p: Partial<UpcomingEvent> = {}) =>
  ({ id, title, start, end: new Date(Date.parse(start) + HOUR).toISOString(), all_day: false, meeting_id: null, attendees: [], ...p }) as unknown as UpcomingEvent;
const upcoming = (p: Partial<Upcoming> = {}): Upcoming => ({ planned: [], with_notes: [], events: [], calendar: 'granted', ...p });

const answer = (v: string | false) => {
  const d = dialogs.current;
  dialogs.current = null;
  d?.resolve(v);
};

beforeEach(() => {
  toasts.list = [];
  dialogs.current = null;
});
afterEach(() => vi.restoreAllMocks());

describe('meetingChoices', () => {
  it('lists the planned meetings and the events still to prepare, soonest first', () => {
    const up = upcoming({
      planned: [planned('p2', 'Atelier Hirondelle', at(30)), planned('p1', null, at(1))],
      events: [
        event('e1', 'Point Nova', at(4)),
        event('done', 'Déjà passé', at(-3)),
        event('day', 'Congés', at(5), { all_day: true }),
        event('linked', 'Atelier Hirondelle', at(30), { meeting_id: 'p2' }),
      ],
    });
    expect(meetingChoices(up).map((c) => c.value)).toEqual(['m:p1', 'e:e1', 'm:p2']);
    expect(meetingChoices(up)[0].label).toMatch(/^Réunion sans titre · /);
  });
});

describe('attachToPlannedMeeting', () => {
  it('attaches to a planned meeting', async () => {
    vi.spyOn(api, 'upcoming').mockResolvedValue(upcoming({ planned: [planned('p1', 'Daily Cygne', at(1))] }));
    const attach = vi.spyOn(api, 'attachMemoToMeeting').mockResolvedValue({} as never);
    const plan = vi.spyOn(api, 'planMeeting');
    const done = attachToPlannedMeeting({ id: 7, confidential: false });
    await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
    expect(dialogs.current?.message).toContain('ni déplacée ni copiée');
    answer('m:p1');
    await done;
    expect(attach).toHaveBeenCalledWith(7, 'p1');
    expect(plan).not.toHaveBeenCalled();
    expect(toasts.list[0]).toMatchObject({ text: 'Note associée à la réunion.', action: { label: 'Voir' } });
  });

  it('plans the meeting of a calendar event first; says a confidential note will be hidden', async () => {
    const e = event('e1', 'Point Nova', at(4));
    vi.spyOn(api, 'upcoming').mockResolvedValue(upcoming({ events: [e] }));
    const plan = vi.spyOn(api, 'planMeeting').mockResolvedValue(planned('new', 'Point Nova', e.start));
    const attach = vi.spyOn(api, 'attachMemoToMeeting').mockResolvedValue({} as never);
    const done = attachToPlannedMeeting({ id: 7, confidential: true });
    await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
    expect(dialogs.current?.message).toContain('masquée');
    answer('e:e1');
    await done;
    expect(plan).toHaveBeenCalledWith('Point Nova', e.start, 'e1');
    expect(attach).toHaveBeenCalledWith(7, 'new');
  });

  it('writes nothing when cancelled, or when no meeting is coming', async () => {
    const attach = vi.spyOn(api, 'attachMemoToMeeting');
    const up = vi.spyOn(api, 'upcoming').mockResolvedValue(upcoming({ planned: [planned('p1', 'Daily Cygne', at(1))] }));
    const done = attachToPlannedMeeting({ id: 7, confidential: false });
    await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
    answer(false);
    await done;
    up.mockResolvedValue(upcoming());
    await attachToPlannedMeeting({ id: 7, confidential: false });
    expect(dialogs.current).toBeNull();
    expect(toasts.list[0].text).toContain('Aucune réunion à venir');
    expect(attach).not.toHaveBeenCalled();
  });
});
