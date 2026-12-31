import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Meeting, ProjectBrief, UpcomingEvent } from '../../lib/types';
import { createMockBackend } from '../../lib/mock';
import { demoWorld } from '../world';

// The fake backend answers the recall before a meeting (#1722) as the core does.
describe('the fake backend and the recall before a meeting', () => {
  // Noon: the seeded « Daily CYGNE » of this morning has been held, whatever the hour of the run.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 11, 17, 12, 0));
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it.each(['- Aucune', '- No open questions.', '- Aucune question ouverte.', 'Pas de question ouverte', '1. None', '1) No open questions', 'Aucune question ouverte à ce jour.', '- RAS', '- [x] Aucune', '- [ ] Aucune'])(
    'reads « %s » as no open question',
    async (nothing) => {
      const b = createMockBackend();
      await b.invoke('edit_report', { id: 'daily-cygne', markdown: `# Daily\n\n## Questions ouvertes\n${nothing}\n` });
      expect((await b.invoke<ProjectBrief>('project_brief', { id: 1 })).questions).toBe('');
    },
  );

  it('keeps a question, whatever its words', async () => {
    const b = createMockBackend();
    await b.invoke('edit_report', { id: 'daily-cygne', markdown: '# Daily\n\n## Questions ouvertes\n- No open questions?\n' });
    expect((await b.invoke<ProjectBrief>('project_brief', { id: 1 })).questions).toBe('- No open questions?');
  });

  it('names the guests of a calendar event as the core does', async () => {
    const who = (name: string | null, email: string | null) => ({ name, email, status: 'accepted', organizer: false, me: false });
    const world = demoWorld('fr', new Date());
    const b = createMockBackend({
      ...world,
      events: [{
        id: 'guests', title: 'Weekly', start: '2026-12-21T10:00:00+01:00', end: '2026-12-21T10:30:00+01:00', all_day: false,
        location: null, url: null, notes: null, calendar: 'Work',
        attendees: [who('guest.one@example.test', 'guest.one@example.test'), who(' ', 'guest_two-bis@example.test'), who(null, null), who('Guest One', null)],
      }],
    });
    const m = await b.invoke<Meeting>('plan_meeting', { title: 'Weekly', scheduledAt: '2026-12-21T10:00:00+01:00', eventId: 'guests' });
    const names = (await b.invoke<{ name: string }[]>('get_participants', { id: m.id })).map((p) => p.name);
    expect(names).toEqual(['Guest One', 'Guest Two Bis']);
  });

  it('puts an occurrence of a linked series into its project as it is prepared', async () => {
    const event = (id: string, day: number): Omit<UpcomingEvent, 'meeting_id'> => ({
      id, title: 'Weekly', start: `2026-12-${day}T10:00:00+01:00`, end: `2026-12-${day}T10:30:00+01:00`, all_day: false,
      location: null, url: null, notes: null, calendar: 'Work', series: 'series-weekly', attendees: [],
    });
    const world = demoWorld('fr', new Date(2026, 11, 17, 12, 0));
    const b = createMockBackend({ ...world, events: [event('first', 21), event('second', 28)] });
    const plan = (eventId: string) => b.invoke<Meeting>('plan_meeting', { title: 'Weekly', scheduledAt: '2026-12-21T10:00:00+01:00', eventId });
    const first = await plan('first');
    const project = world.projects[0].id;
    await b.invoke('set_meeting_project', { meetingId: first.id, projectId: project });
    await b.invoke('link_calendar_series', { meetingId: first.id, link: true });

    const second = await b.invoke<Meeting>('plan_meeting', { title: 'Weekly', scheduledAt: '2026-12-28T10:00:00+01:00', eventId: 'second' });
    expect(second.project_id).toBe(project);
  });
});
