// What « Enregistrer une réunion » offers: the meetings of this hour that take place around the phone.
import type { Meeting, Upcoming, UpcomingEvent } from '../lib/types';
import { callAppName, callName } from './calls';

export type Choice = { key: string; at: string; until: string | null; meeting?: Meeting; event?: UpcomingEvent };

/** Listened to around the microphone, not in a call (`call_app`). */
export const isRoom = (m: Pick<Meeting, 'call_app'>): boolean => m.call_app === 'room';

const MINUTE = 60_000;
/** A meeting is offered from half an hour before it… */
const BEFORE = 30 * MINUTE;
/** … to half an hour after it started, or to its end. */
const AFTER = 30 * MINUTE;
const MOST = 3;

export const meetingChoice = (m: Meeting): Choice => ({ key: m.id, at: m.started_at, until: null, meeting: m });
export const eventChoice = (e: UpcomingEvent): Choice => ({ key: `e ${e.id}`, at: e.start, until: e.end, event: e });

/** The nearest first; `asked` before them all, whatever its hour. A call is not offered: a phone does not hear it. */
export function choices(u: Upcoming | null, now: Date, asked: Choice | null = null): Choice[] {
  const t = now.getTime();
  const near = [
    ...(u?.planned ?? []).filter((m) => !callAppName(m.call_app)).map(meetingChoice),
    ...(u?.events ?? []).filter((e) => !e.meeting_id && !e.all_day && !callName(e.url)).map(eventChoice),
  ]
    .filter((c) => c.key !== asked?.key)
    .filter((c) => Date.parse(c.at) - BEFORE <= t && t <= Math.max(Date.parse(c.at) + AFTER, Date.parse(c.until ?? '') || 0))
    .sort((a, b) => Math.abs(Date.parse(a.at) - t) - Math.abs(Date.parse(b.at) - t));
  return [...(asked ? [asked] : []), ...near].slice(0, MOST);
}
