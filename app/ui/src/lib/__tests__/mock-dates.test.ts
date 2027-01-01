// The dates the fake backend writes in its made-up texts are those of the app and of the core: in French, « 1er » for the first
// of a month, and for it only.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMockBackend } from '../mock';
import { seedMeetings } from '../mock-data';
import type { Extract, Segment, Settings } from '../types';

afterEach(() => vi.useRealTimers());

const DAYS = ['01', '02', '11', '21'];
const FRENCH = ['1er janvier 2027', '2 janvier 2027', '11 janvier 2027', '21 janvier 2027'];
const at = (day: string) => vi.useFakeTimers({ now: new Date(`2027-01-${day}T15:00:00+01:00`), toFake: ['Date'] });

describe('mock: the first of a month', () => {
  it.each([
    ['fr', FRENCH],
    ['en', ['1 January 2027', '2 January 2027', '11 January 2027', '21 January 2027']],
  ])('in the context line of an extract (%s)', async (language, expected) => {
    const lines: string[] = [];
    for (const day of DAYS) {
      at(day);
      const b = createMockBackend();
      const settings = await b.invoke<Settings>('get_settings');
      await b.invoke('save_settings', { settings: { ...settings, profile: { ...settings.profile, language } } });
      const [seg] = await b.invoke<Segment[]>('get_transcript', { id: 'daily-cygne' });
      const x = await b.invoke<Extract>('create_extract', { meetingId: 'daily-cygne', segmentIds: [seg.id] });
      lines.push((await b.invoke<string>('export_extract', { id: x.id, format: 'txt' })).split('\n')[0]);
    }
    expect(lines.map((l) => l.split(', ').at(-2))).toEqual(expected);
  });

  it('in the titles of the made-up summaries, always in French', () => {
    // The daily meeting is today's, the architecture review yesterday's.
    const titles = (id: string, days: string[]) => days.map((day) => {
      at(day);
      return seedMeetings().find((m) => m.meeting.id === id)!.reports[0].markdown.split('\n')[0].split(' — ').at(-1);
    });
    expect(titles('daily-cygne', DAYS)).toEqual(FRENCH);
    expect(titles('revue-archi-brindille', ['02', '03', '12', '22'])).toEqual(FRENCH);
  });
});
