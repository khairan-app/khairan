// The fake backend's calendars follow the core's rules of identity, and go with "Delete everything".
import { describe, expect, it } from 'vitest';
import { createMockBackend } from '../mock';
import type { CalendarSource } from '../types';

const add = (b: ReturnType<typeof createMockBackend>, source: string) => b.invoke<CalendarSource[]>('add_calendar_source', { source });

describe('the calendars of the fake backend', () => {
  it('takes webcal:// and https:// for one calendar, and two addresses for two', async () => {
    const b = createMockBackend();
    await add(b, 'https://calendar.example.org/Aa.ics');
    await expect(add(b, 'webcal://calendar.example.org/Aa.ics')).rejects.toBeTruthy();
    const list = await add(b, 'https://calendar.example.org/BB.ics');
    expect(new Set(list.map((s) => s.id)).size).toBe(2);
    await b.invoke('remove_calendar_source', { id: list[0].id });
    expect(await add(b, 'webcal://calendar.example.org/Aa.ics')).toHaveLength(2);
  });

  it('forgets them with everything else', async () => {
    const b = createMockBackend();
    await add(b, 'https://calendar.example.org/team.ics');
    await b.invoke('delete_all_data');
    expect(await b.invoke('list_calendar_sources')).toEqual([]);
  });
});
