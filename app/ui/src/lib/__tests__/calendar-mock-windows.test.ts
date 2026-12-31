// On Windows the fake backend refuses what the core refuses, and shows no meeting before a calendar is added.
import { describe, expect, it, vi } from 'vitest';
import { createMockBackend } from '../mock';

vi.mock('../platform', async (original) => ({ ...(await original<typeof import('../platform')>()), isWindows: true, isLinux: false, isMac: false, platform: 'windows' }));

type State = { calendar: string; events?: unknown[] };

describe('the calendars of the fake backend on Windows', () => {
  it('refuses the paths and addresses that the core refuses', async () => {
    const b = createMockBackend();
    for (const source of [
      'C:\\Calendars\\NUL.ics',
      'C:\\Calendars\\com1\\team.ics',
      'C:\\Calendars\\team.ics:secret',
      'C:\\',
      '/tmp/team.ics',
      'https://calendar.example.org\\private-token',
      'https://calendar.example.org/private token',
      'https://:443/team.ics',
      '#team.ics',
      'C:\\a\tb.ics',
    ])
      await expect(b.invoke('add_calendar_source', { source }), source).rejects.toBeTruthy();
    expect(await b.invoke('list_calendar_sources')).toEqual([]);
    for (const source of ['C:\\Calendars\\team.ics', 'D:/nulle/console.ics', '~\\team.ics', 'https://calendar.example.org/team.ics'])
      await b.invoke('add_calendar_source', { source });
    expect(await b.invoke('list_calendar_sources')).toHaveLength(4);
  });

  it('says the same of the calendar to the permissions and to the coming meetings', async () => {
    const b = createMockBackend();
    const both = async () => [await b.invoke<State>('get_permissions'), await b.invoke<State>('upcoming')] as const;
    let [permissions, upcoming] = await both();
    expect([permissions.calendar, upcoming.calendar, upcoming.events]).toEqual(['unknown', 'unknown', []]);
    const [added] = await b.invoke<{ id: string }[]>('add_calendar_source', { source: 'https://calendar.example.org/team.ics' });
    [permissions, upcoming] = await both();
    expect([permissions.calendar, upcoming.calendar]).toEqual(['granted', 'granted']);
    expect(upcoming.events?.length).toBeGreaterThan(0);
    await b.invoke('remove_calendar_source', { id: added.id });
    [permissions, upcoming] = await both();
    expect([permissions.calendar, upcoming.calendar, upcoming.events]).toEqual(['unknown', 'unknown', []]);
  });
});
