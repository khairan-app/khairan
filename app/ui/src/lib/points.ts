// Points to raise at a planned meeting (#1098): the check boxes written in the notes prepared before
// it, as the core reads them (`points.rs`).
import { clockDuration, time, upcomingDay } from './format';
import { t } from './i18n.svelte';
import type { Meeting, MeetingDetail, Note, NotePoint, PointState } from './types';

/** `details`: the lines under it that are not points themselves, as written. */
export type PlannedPoint = { noteId: number; text: string; ticked: boolean; details: string[] };

const TASK = /^\s*(?:[-*+]|\d{1,9}[.)]) +\[([ xX])\][ \t](.*)$/;

/** As `isBeforeMeeting` of the notepad, which the fake backend cannot import (a cycle through `api.ts`). */
const before = (n: Note, m: Pick<Meeting, 'status' | 'started_at'>) =>
  n.at_s === null && (m.status === 'planned' || (!!n.ts && Date.parse(n.ts) <= Date.parse(m.started_at)));

export function plannedPoints(notes: readonly Note[], meeting: Pick<Meeting, 'status' | 'started_at'>): PlannedPoint[] {
  const points: PlannedPoint[] = [];
  // The points a following line can be under, the deepest last.
  const open: { depth: number; point: PlannedPoint }[] = [];
  for (const n of notes) {
    if (n.private || n.kind === 'mark' || !before(n, meeting)) continue;
    const [first, ...rest] = n.text.split('\n').filter((l) => l.trim() !== '');
    if (first === undefined) continue;
    const depth = indent(first);
    while (open.length && open[open.length - 1].depth >= depth) open.pop();
    const found = TASK.exec(first);
    const text = found?.[2].trim();
    if (found && text) {
      const point = { noteId: n.id, text, ticked: found[1] !== ' ', details: rest };
      points.push(point);
      open.push({ depth, point });
    } else open.at(-1)?.point.details.push(first, ...rest);
  }
  return points;
}

/** The width of the blanks a line starts with, a tab counting for four. */
const indent = (line: string) => /^\s*/.exec(line)![0].replaceAll('\t', '    ').length;

/** A ticked box says « covered », whatever is stored. */
export function pointState(p: PlannedPoint, stored: NotePoint | undefined): PointState {
  return p.ticked ? 'covered' : (stored?.state ?? 'unverified');
}

/** Not covered, and not already carried over to a meeting that still exists. */
export function canCarry(p: PlannedPoint, stored: NotePoint | undefined): boolean {
  return pointState(p, stored) !== 'covered' && !stored?.carried?.started_at;
}

export function stateLabel(state: PointState): string {
  return state === 'covered' ? t('Abordé') : state === 'not_covered' ? t('Pas abordé') : t('Non vérifié');
}

export function carriedLabel(c: NonNullable<NotePoint['carried']>): string {
  if (!c.started_at) return t('Reporté · réunion supprimée');
  return t('Reporté · {meeting}', { meeting: `${c.title ?? t('Réunion sans titre')}, ${upcomingDay(c.started_at)} ${time(c.started_at)}` });
}

/** What the notepad shows next to each point of the meeting page, by line. */
export function pointLabels(detail: MeetingDetail): Map<number, string> {
  const stored = new Map((detail.point_states ?? []).map((s) => [s.note_id, s]));
  const held = detail.meeting.status !== 'planned' && detail.meeting.status !== 'live';
  const out = new Map<number, string>();
  for (const p of plannedPoints(detail.notes, detail.meeting)) {
    const s = stored.get(p.noteId);
    const parts: string[] = [];
    if (held) {
      const state = pointState(p, s);
      parts.push(stateLabel(state));
      if (state === 'covered' && s?.at_s != null) parts.push(clockDuration(s.at_s));
    }
    if (s?.carried) parts.push(carriedLabel(s.carried));
    if (parts.length) out.set(p.noteId, parts.join(' · '));
  }
  return out;
}
