// On Linux the fake backend says, as the core does, whether there is any calendar to read, and keeps what was written by hand.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBackend } from '../mock';
import type { CalendarSource } from '../types';

vi.mock('../platform', async (original) => ({ ...(await original<typeof import('../platform')>()), isWindows: false, isLinux: true, isMac: false, platform: 'linux' }));

type State = { calendar: string; events?: unknown[] };
const upcoming = (b: ReturnType<typeof createMockBackend>) => b.invoke<State>('upcoming');

describe('the calendars of the fake backend on Linux', () => {
  afterEach(() => window.history.replaceState(null, '', '/'));

  it('has those of GNOME, and without them says that there is none until one is added', async () => {
    const b = createMockBackend();
    expect((await upcoming(b)).calendar).toBe('granted');
    (window as unknown as { __stenoMock: { permission: (kind: string, value: string) => void } }).__stenoMock.permission('calendar', 'unknown');
    expect(await upcoming(b)).toMatchObject({ calendar: 'none', events: [] });
    await expect(b.invoke('add_calendar_source', { source: 'C:\\Calendars\\team.ics' })).rejects.toBeTruthy();
    await b.invoke('add_calendar_source', { source: '/home/camille/team.ics' });
    const after = await upcoming(b);
    expect(after.calendar).toBe('granted');
    expect(after.events?.length).toBeGreaterThan(0);
    await b.invoke('delete_all_data');
    expect((await upcoming(b)).calendar).toBe('none');
  });

  it('keeps what was written by hand, whatever is asked', async () => {
    window.history.replaceState(null, '', '/?calendars=by-hand');
    const b = createMockBackend();
    const list = await b.invoke<CalendarSource[]>('list_calendar_sources');
    expect(list.map((s) => s.by_hand)).toEqual([true, true]);
    expect(await b.invoke('remove_calendar_source', { id: list[0].id })).toEqual(list);
    await b.invoke('add_calendar_source', { source: '/home/camille/team.ics' });
    await b.invoke('delete_all_data');
    expect(await b.invoke('list_calendar_sources')).toEqual(list);
  });

  it('keeps the line written by hand of a calendar that was added in Settings too', async () => {
    window.history.replaceState(null, '', '/?calendars=both');
    for (const [command, given] of [['remove_calendar_source', { id: 'cal-both' }], ['delete_all_data', undefined]] as const) {
      const b = createMockBackend();
      expect((await b.invoke<CalendarSource[]>('list_calendar_sources')).map((s) => s.by_hand)).toEqual([false]);
      await b.invoke(command, given);
      expect((await b.invoke<CalendarSource[]>('list_calendar_sources')).map((s) => s.by_hand)).toEqual([true]);
    }
  });
});
