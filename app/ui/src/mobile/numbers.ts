// Numbers and hours as the phone writes them: the thousands apart, and « 3:15 PM » where the day is cut in two.
import { clockDuration, duration as sharedDuration, secondsDuration, shortDuration, time as sharedTime } from '../lib/format';
import { locale, t, tn as sharedTn } from '../lib/i18n.svelte';

/** « 1 300 », « 1,300 ». */
export const count = (n: number): string => n.toLocaleString(locale());

/** The computer's `tn`, whose `{n}` has its thousands apart. */
export const tn = (n: number, one: string, many: string, vars?: Record<string, string | number>): string => sharedTn(n, one, many, { n: count(n), ...vars });

/** « 340 Ko », « 34 Mo », « 2,4 Go »: in thousands, as a phone counts its own room. */
export function weight(bytes: number): string {
  if (bytes < 1e6) return t('{n} Ko', { n: count(Math.ceil(bytes / 1e3)) });
  if (bytes < 1e9) return t('{n} Mo', { n: count(Math.round(bytes / 1e6)) });
  return t('{n} Go', { n: (bytes / 1e9).toLocaleString(locale(), { maximumFractionDigits: 1 }) });
}

const clocks = new Map<string, Intl.DateTimeFormat | null>();
/** The clock of the places that count to twelve, without a zero before the hour; `null` elsewhere. */
function twelve(): Intl.DateTimeFormat | null {
  const tag = locale();
  let clock = clocks.get(tag);
  if (clock === undefined) {
    const f = new Intl.DateTimeFormat(tag, { hour: 'numeric', minute: '2-digit' });
    clocks.set(tag, (clock = f.resolvedOptions().hour12 ? f : null));
  }
  return clock;
}

/** « 09:30 », « 9:30 AM ». */
export function time(iso: string | null | undefined): string {
  const clock = iso ? twelve() : null;
  const d = new Date(iso ?? '');
  return clock && Number.isFinite(d.getTime()) ? clock.format(d) : sharedTime(iso);
}

/** « 45 min », « 1 h 05 »; « 23 s » for a meeting stopped at once. */
export function duration(from: string, to: string): string {
  const short = new Date(to).getTime() - new Date(from).getTime() < 59_500;
  return (short && shortDuration(from, to)) || sharedDuration(from, to);
}

/** A second of a recording: « 08:12 », « 1:02:03 ». */
export function second(s: number): string {
  const [h, m, r] = [Math.floor(s / 3600), Math.floor(s / 60) % 60, Math.floor(s) % 60].map((n) => String(n).padStart(2, '0'));
  return h === '00' ? `${m}:${r}` : `${Number(h)}:${m}:${r}`;
}

/** The same for a screen reader, which would say « 08:12 » as a time of the day: « 8 min 12 s », « 1 h 02 ». */
export const secondInWords = (s: number): string => (s < 3600 ? secondsDuration(Math.floor(s)) : clockDuration(s, false));

/** Longer than « 09:30 »: the column of the hours is wider (`mobile.css`). */
export const wideClock = (): boolean => time(new Date(2026, 0, 1, 12, 45).toISOString()).length > 5;
