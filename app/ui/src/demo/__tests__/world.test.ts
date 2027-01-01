import { describe, expect, it } from 'vitest';
import { isEmptyBody, splitReport } from '../../lib/report';
import type { Lang } from '../../lib/i18n.svelte';
import { CYGNE, DAILY, demoWorld, RETRY_NOTE } from '../world';

const LANGS: Lang[] = ['fr', 'en'];
/** Hours at which « today » is hard: just after midnight, early, late, on a Monday, when the clocks change. */
const TIMES = ['2027-01-13T00:05', '2027-01-13T07:40', '2027-01-13T14:20', '2027-01-13T23:50', '2027-01-11T09:00', '2027-03-28T10:30'].map((s) => new Date(s));

/** Every text of the world, with where it is. */
function texts(value: unknown, at = ''): [string, string][] {
  if (typeof value === 'string') return [[at, value]];
  if (value && typeof value === 'object') return Object.entries(value).flatMap(([k, v]) => texts(v, `${at}.${k}`));
  return [];
}

describe.each(LANGS)('the made-up world of the demo (%s)', (lang) => {
  it.each(TIMES)('has no meeting, note or question later than now (%s)', (now) => {
    const w = demoWorld(lang, now);
    const past = [
      ...w.meetings.flatMap((m) => [m.meeting.started_at, m.meeting.ended_at!, ...m.reports.map((r) => r.generated_at), ...m.actions.flatMap((a) => a.check?.checked_at ?? [])]),
      ...w.memos.flatMap((m) => [m.created_at, m.updated_at]),
      ...w.history.map((r) => r.created_at),
    ];
    // Just after midnight, a meeting of the day cannot be over: it ends within the hour.
    const latest = now.getTime() + (now.getHours() === 0 ? 60 : 0) * 60_000;
    for (const t of past) expect(new Date(t).getTime()).toBeLessThanOrEqual(latest);
    for (const e of w.events) expect(new Date(e.start).getTime()).toBeGreaterThan(now.getTime());
  });

  it.each(TIMES)('holds the daily meeting on the day of the visit (%s)', (now) => {
    const daily = demoWorld(lang, now).meetings.find((m) => m.meeting.id === DAILY)!;
    expect(new Date(daily.meeting.started_at).toDateString()).toBe(now.toDateString());
    expect(daily.meeting.project_id).toBe(CYGNE);
  });

  it('gives each decision and each action of the daily the sentences they come from', () => {
    const daily = demoWorld(lang, TIMES[2]).meetings.find((m) => m.meeting.id === DAILY)!;
    const said = new Set(daily.segments.map((s) => s.id));
    for (const x of [...daily.decisions, ...daily.actions]) {
      expect(x.source?.segment_ids.length, x.text).toBeGreaterThan(0);
      for (const id of x.source!.segment_ids) expect(said).toContain(id);
    }
  });

  it('writes summaries that the interface can read back', () => {
    for (const m of demoWorld(lang, TIMES[2]).meetings.filter((x) => x.reports.length)) {
      const { brief, decisions, actions } = splitReport(m.reports.at(-1)!.markdown);
      for (const part of [brief, decisions, actions]) expect(isEmptyBody(part?.body ?? ''), m.meeting.title!).toBe(false);
    }
  });

  it('cites, in its notes, only what exists', () => {
    const w = demoWorld(lang, TIMES[2]);
    const cited = w.memos.flatMap((m) => [...m.body.matchAll(/steno:(meeting|decision|action)\/([^)/]+)(?:\/(\d+))?/g)].map((x) => x.slice(1)));
    expect(cited.length).toBeGreaterThan(4);
    for (const [kind, meeting, id] of cited) {
      const m = w.meetings.find((x) => x.meeting.id === meeting);
      expect(m, meeting).toBeDefined();
      if (kind !== 'meeting') expect((kind === 'decision' ? m!.decisions : m!.actions).map((x) => String(x.id))).toContain(id);
    }
    expect(w.memos.find((m) => m.id === RETRY_NOTE)!.body).toContain(`steno:decision/${DAILY}/`);
  });

  it('leads nowhere: every address is one of example.com', () => {
    for (const [at, s] of texts(demoWorld(lang, TIMES[2]))) {
      for (const [url] of s.matchAll(/https?:\/\/[^\s)]+/g)) expect(new URL(url).hostname, at).toMatch(/(^|\.)example\.com$/);
      expect(s, at).not.toMatch(/\S@\S+\.\w/);
    }
  });

  it('keeps the confidential meeting and note away from the AI', () => {
    const w = demoWorld(lang, TIMES[2]);
    const secret = w.meetings.filter((m) => m.meeting.confidential);
    expect(secret).toHaveLength(1);
    expect(secret[0]).toMatchObject({ reports: [], requests: [], decisions: [], actions: [] });
    expect(w.memos.some((m) => m.confidential)).toBe(true);
  });
});

it('dates a summary as the app does: French writes « 1er », for the first only', () => {
  const days = (lang: Lang) => ['01', '02', '11', '21'].map((day) => {
    const daily = demoWorld(lang, new Date(`2027-01-${day}T14:20`)).meetings.find((m) => m.meeting.id === DAILY)!;
    return daily.reports[0].markdown.split('\n')[0].split(' — ').at(-1);
  });
  expect(days('fr')).toEqual(['1er janvier 2027', '2 janvier 2027', '11 janvier 2027', '21 janvier 2027']);
  expect(days('en')).toEqual(['1 January 2027', '2 January 2027', '11 January 2027', '21 January 2027']);
});

it('is the same world in both languages', () => {
  const [fr, en] = LANGS.map((l) => demoWorld(l, TIMES[2]));
  const shape = (w: typeof fr) => w.meetings.map((m) => [m.meeting.id, m.meeting.started_at, m.segments.length, m.decisions.length, m.actions.map((a) => [a.status, a.due, a.check?.status])]);
  expect(shape(en)).toEqual(shape(fr));
  expect(en.memos.map((m) => m.body.split('\n').length)).toEqual(fr.memos.map((m) => m.body.split('\n').length));
});

it('has no French left in English', () => {
  const w = { ...demoWorld('en', TIMES[2]), settings: null };
  for (const [at, s] of texts(w)) expect(s, at).not.toMatch(/[àâçèéêîôùûœ«»]|\b(les|des|une|avec|pour|dans|sur)\b/i);
});
