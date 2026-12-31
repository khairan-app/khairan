import { describe, expect, it } from 'vitest';
import type { Meeting, ProjectBrief, UpcomingEvent } from '../../lib/types';
import { createMockBackend } from '../../lib/mock';
import { demoWorld } from '../world';

// The fake backend answers the recall before a meeting (#1722) as the core does.
describe('the fake backend and the recall before a meeting', () => {
  it.each(['- Aucune', '- No open questions.', '- Aucune question ouverte.', 'Pas de question ouverte'])(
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
