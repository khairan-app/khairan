import { afterAll, afterEach, describe, expect, it, vi } from 'vitest';
import { calendarDate, dayLabel, inWords, shortDate, time } from '../format';
import { setLang } from '../i18n.svelte';
import { time as phoneTime } from '../../mobile/numbers';

// `vitest.config.ts` pins Europe/Paris, east of UTC, where a date-only due date parsed at UTC
// midnight still lands on the right day. Run this file west of UTC (#428).
const pinned = process.env.TZ;
process.env.TZ = 'America/New_York';
// Dates of another year show it (#429): pin the clock so the expectations hold every year.
vi.useFakeTimers({ toFake: ['Date'] });
vi.setSystemTime(new Date('2026-12-05T12:00:00Z'));
afterAll(() => {
  vi.useRealTimers();
  process.env.TZ = pinned;
});

describe('due dates west of UTC', () => {
  it('runs in a zone with a negative UTC offset', () => {
    expect(new Date('2026-12-05T12:00:00Z').getTimezoneOffset()).toBeGreaterThan(0);
  });

  it('shows a date-only due date on its own day', () => {
    expect(shortDate('2026-12-05')).toBe('5 déc.');
    expect(shortDate('2027-01-01')).toBe('1er janv. 2027');
  });

  it('builds a date-only value at local midnight', () => {
    const d = calendarDate('2026-12-05');
    expect([d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()]).toEqual([2026, 11, 5, 0]);
  });

  it('keeps instants with a time as instants', () => {
    expect(shortDate('2026-12-05T02:00:00Z')).toBe('4 déc.');
  });
});

describe('a computer that changes time zone while the app is open', () => {
  afterEach(() => {
    process.env.TZ = 'America/New_York';
    setLang('fr');
  });

  it('writes the hours and the days of the zone it is in now', () => {
    const written = () => [time('2026-12-05T23:30:00Z'), dayLabel('2026-12-02T23:30:00Z'), shortDate('2027-01-01')];
    expect(written()).toEqual(['18:30', 'Mercredi 2 décembre', '1er janv. 2027']);
    process.env.TZ = 'Europe/Paris';
    expect(written()).toEqual(['00:30', 'Jeudi 3 décembre', '1er janv. 2027']);
    process.env.TZ = 'America/New_York';
    expect(written()).toEqual(['18:30', 'Mercredi 2 décembre', '1er janv. 2027']);
  });

  it('writes a calendar day as that day, not as the day before', () => {
    const newYear = () => inWords(calendarDate('2027-01-01'), { weekday: 'long', day: 'numeric', month: 'long' });
    expect(newYear()).toBe('vendredi 1er janvier');
    process.env.TZ = 'Europe/Paris';
    expect(newYear()).toBe('vendredi 1er janvier');
  });

  it.each([
    ['in winter only', 'Europe/Paris', '2026-07-05T12:00:00Z', '14:00', 'Africa/Lagos', '13:00'],
    ['but in the month of Ramadan', 'Africa/Algiers', '2026-03-01T12:00:00Z', '13:00', 'Africa/Casablanca', '12:00'],
  ])('tells apart two zones that have the same hour %s', (_, from, at, before, to, after) => {
    process.env.TZ = from;
    expect(time(at)).toBe(before);
    process.env.TZ = to;
    expect(time(at)).toBe(after);
  });

  it('follows the change of the clocks within one zone', () => {
    process.env.TZ = 'Europe/Paris';
    expect(['2026-10-24T22:30:00Z', '2026-10-25T00:30:00Z', '2026-10-25T01:30:00Z'].map((at) => time(at))).toEqual(['00:30', '02:30', '02:30']);
  });

  it('does so for the hours of the phone, which count to twelve in English', () => {
    setLang('en');
    const evening = () => phoneTime('2026-12-05T23:30:00Z').replace(/\s/g, ' ');
    expect(evening()).toBe('6:30 PM');
    process.env.TZ = 'Europe/Paris';
    expect(evening()).toBe('12:30 AM');
  });

  it('writes the right day of a time when Paris was 9 minutes and 21 seconds ahead', () => {
    process.env.TZ = 'Europe/Paris';
    expect(shortDate('1900-01-01')).toBe('1er janv. 1900');
  });
});
