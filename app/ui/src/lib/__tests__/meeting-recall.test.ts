import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, Meeting, MeetingDetail, ProjectBrief as Brief, UpcomingEvent } from '../types';
import { i18n } from '../i18n.svelte';
import { router } from '../router.svelte';
import Today from '../../routes/Today.svelte';
import PlannedPanel from '../../routes/meeting/PlannedPanel.svelte';

// The recall before a planned meeting (#1722): one line on the next meeting of « Aujourd'hui »,
// which opens the brief on the meeting's page, with or without a project.

const mocks = vi.hoisted(() => ({
  meetingBrief: vi.fn(),
  projectBrief: vi.fn(),
  upcoming: vi.fn(),
  planMeeting: vi.fn(),
  setParticipants: vi.fn(),
  handlers: new Map<string, () => void>(),
  /** The events somebody stopped listening to. */
  offs: [] as string[],
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  openExternal: () => {},
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        k in mocks
          ? mocks[k as keyof typeof mocks]
          : async () => (k === 'getSettings' ? {} : k === 'liveState' || k === 'getDayNote' ? null : k === 'listDayNotes' || k === 'listMemoSummaries' ? { memos: [], next: null, total: 0 } : k === 'getMeetingContext' ? { text: '', files: [] } : []),
    },
  ),
  // The last one to listen: the screen or the card under test.
  onEvent: (name: string, f: () => void) => {
    mocks.handlers.set(name, f);
    return () => mocks.offs.push(name);
  },
  onResync: () => () => {},
}));

let target: HTMLElement;
let components: ReturnType<typeof mount>[] = [];
async function settle() {
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const inMinutes = (min: number) => new Date(Date.now() + min * 60_000).toISOString();
const planned = (id: string, min: number, project_id: number | null = null): Meeting => ({
  id, title: `Weekly ${id}`, title_source: 'calendar', started_at: inMinutes(min), ended_at: null, status: 'planned',
  confidential: false, project_id,
} as Meeting);
const event = (id: string, min: number): UpcomingEvent => ({
  id, title: 'Weekly review', start: inMinutes(min), end: inMinutes(min + 30), all_day: false, location: null, url: null, notes: null,
  calendar: 'Work', attendees: [], meeting_id: null,
});
const action = (id: number): Action => ({
  id, meeting_id: 'w1', owner: null, text: `Action ${id}`, due: null, status: 'open', meeting_title: 'Weekly',
});
const brief = (actions: number, decisions: number, questions = ''): Brief => ({
  last_meeting: actions || decisions || questions ? { id: 'w1', title: 'Weekly w1', started_at: inMinutes(-7 * 24 * 60) } : null,
  actions: Array.from({ length: actions }, (_, i) => action(i + 1)),
  decisions: Array.from({ length: decisions }, (_, i) => ({ id: i + 1, meeting_id: 'w1', text: `Decision ${i + 1}`, created_at: '2026-12-10T10:00:00Z' })),
  questions,
});
const day = (next: { planned?: Meeting[]; events?: UpcomingEvent[] }) =>
  mocks.upcoming.mockResolvedValue({ planned: [], events: [], with_notes: [], calendar: 'granted', ...next });

async function today() {
  components.push(mount(Today, { target }));
  await settle();
}
const lines = () => [...target.querySelectorAll<HTMLElement>('.recall')];
/** What a line shows, without what only a screen reader reads. */
const shown = (el: HTMLElement) => {
  const copy = el.cloneNode(true) as HTMLElement;
  for (const hidden of copy.querySelectorAll('.sr-only')) hidden.remove();
  return copy.textContent?.replace(/\s+/g, ' ').trim();
};

beforeEach(() => {
  // Noon, local time: the meetings a few hours away are of the same day.
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 11, 17, 12, 0));
  target = document.createElement('div');
  document.body.appendChild(target);
  location.hash = '';
  router.route = { path: '/', parts: [], query: {} };
  for (const m of Object.values(mocks)) if ('mockReset' in m) m.mockReset();
  mocks.handlers.clear();
  mocks.offs.length = 0;
  mocks.meetingBrief.mockResolvedValue(brief(3, 2));
  day({ planned: [planned('next', 60), planned('after', 120)] });
});

afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
  i18n.lang = 'fr';
  vi.useRealTimers();
});

describe('the line of the next meeting', () => {
  it('says what there is to recall, on the next meeting only, and leads to its brief', async () => {
    day({ planned: [planned('past', -60), planned('next', 60), planned('after', 120)] });
    await today();

    expect(lines().map(shown)).toEqual(['3 actions ouvertes, 2 décisions la dernière fois']);
    expect(lines()[0].getAttribute('href')).toBe('#/meetings/next?focus=brief');
    expect(lines()[0].closest('li')?.textContent).toContain('Weekly next');
    expect(mocks.meetingBrief.mock.calls).toEqual([[{ meetingId: 'next' }]]);
  });

  it.each([
    ['fr', 1, 1, '1 action ouverte, 1 décision la dernière fois'],
    ['fr', 0, 2, '2 décisions la dernière fois'],
    ['fr', 2, 0, '2 actions ouvertes'],
    ['en', 1, 1, '1 open action, 1 decision last time'],
    ['en', 3, 2, '3 open actions, 2 decisions last time'],
  ] as const)('%s, %i actions and %i decisions', async (lang, actions, decisions, text) => {
    i18n.lang = lang;
    mocks.meetingBrief.mockResolvedValue(brief(actions, decisions));
    await today();

    expect(lines().map(shown)).toEqual([text]);
  });

  it('says that questions were left open when that is all there is', async () => {
    mocks.meetingBrief.mockResolvedValue(brief(0, 0, '- Who books the room?'));
    await today();

    expect(lines().map(shown)).toEqual(['Questions restées ouvertes']);
  });

  it('is absent when there is nothing to recall', async () => {
    mocks.meetingBrief.mockResolvedValue(brief(0, 0));
    await today();

    expect(mocks.meetingBrief).toHaveBeenCalledTimes(1);
    expect(lines()).toEqual([]);
  });

  it('ignores an answer that arrives after a newer one', async () => {
    const answers: ((b: Brief) => void)[] = [];
    mocks.meetingBrief.mockImplementation(() => new Promise<Brief>((r) => answers.push(r)));
    await today();
    mocks.handlers.get('steno://meetings')!();
    await settle();
    expect(answers).toHaveLength(2);
    answers[1](brief(2, 0));
    await settle();
    answers[0](brief(3, 2));
    await settle();

    expect(lines().map(shown)).toEqual(['2 actions ouvertes']);
  });

  it('reads the recall again once a summary changes', async () => {
    await today();
    mocks.meetingBrief.mockResolvedValue(brief(1, 0));
    mocks.handlers.get('steno://report')!();
    await settle();

    expect(lines().map(shown)).toEqual(['1 action ouverte']);
  });

  it('prepares a calendar event as it opens its brief', async () => {
    day({ events: [event('evt-weekly', 60)] });
    mocks.planMeeting.mockResolvedValue(planned('made', 60));
    await today();

    expect(mocks.meetingBrief.mock.calls).toEqual([[{ eventId: 'evt-weekly' }]]);
    lines()[0].click();
    await settle();

    expect(mocks.planMeeting).toHaveBeenCalledWith('Weekly review', expect.any(String), 'evt-weekly');
    expect(location.hash).toBe('#/meetings/made?focus=brief');
  });

  it('prepares the event once, however fast it is clicked', async () => {
    day({ events: [event('evt-weekly', 60)] });
    let fail!: (e: string) => void;
    mocks.planMeeting.mockImplementation(() => new Promise((_, reject) => (fail = reject)));
    await today();
    const prepare = () => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Préparer')!;

    lines()[0].click();
    flushSync();
    lines()[0].click();
    prepare().click();

    expect(mocks.planMeeting).toHaveBeenCalledTimes(1);
    // Once the call is over, the line can be used again.
    fail('no');
    await settle();
    lines()[0].click();
    expect(mocks.planMeeting).toHaveBeenCalledTimes(2);
  });
});

describe('the page of a planned meeting', () => {
  async function page(meeting: Meeting) {
    components.push(mount(PlannedPanel, { target, props: { detail: { meeting, notes: [], decisions: [], actions: [] } as unknown as MeetingDetail } }));
    await settle();
  }
  const section = () => [...target.querySelectorAll('h2')].find((h) => h.textContent?.includes('Brief'))?.closest('section');

  it('shows the recall of a meeting without a project, and where it comes from', async () => {
    await page(planned('next', 60));

    expect(mocks.meetingBrief).toHaveBeenCalledWith({ meetingId: 'next' });
    expect(mocks.projectBrief).not.toHaveBeenCalled();
    expect(section()?.hidden).toBe(false);
    expect(section()?.textContent).toContain('Action 3');
    expect(section()?.textContent).toContain('Decision 2');
    expect(section()?.querySelector('a[href="#/meetings/w1"]')?.textContent).toBe('Weekly w1');
  });

  it('shows no brief without a project when there is nothing to recall', async () => {
    mocks.meetingBrief.mockResolvedValue(brief(0, 0));
    await page(planned('next', 60));

    expect(section()?.hidden).toBe(true);
  });

  it('reads the recall again once the invited people change', async () => {
    mocks.meetingBrief.mockResolvedValueOnce(brief(0, 0));
    mocks.setParticipants.mockResolvedValue([{ name: 'Nora', email: null, source: 'manual' }]);
    await page(planned('next', 60));
    expect(section()?.hidden).toBe(true);

    const name = target.querySelector<HTMLInputElement>('.people input')!;
    name.value = 'Nora';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    name.closest('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();

    expect(mocks.setParticipants).toHaveBeenCalled();
    expect(section()?.hidden).toBe(false);
  });

  /** Invites someone on the page, which replaces the card while its first read is still on its way. */
  async function inviteWhileReading() {
    const answers: ((b: Brief) => void)[] = [];
    mocks.meetingBrief.mockImplementation(() => new Promise<Brief>((r) => answers.push(r)));
    mocks.setParticipants.mockResolvedValue([{ name: 'Nora', email: null, source: 'manual' }]);
    await page(planned('next', 60));
    const name = target.querySelector<HTMLInputElement>('.people input')!;
    name.value = 'Nora';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    name.closest('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(answers).toHaveLength(2);
    return answers;
  }

  it('is not hidden by the answer of a card it replaced', async () => {
    const answers = await inviteWhileReading();
    answers[1](brief(1, 0));
    await settle();
    answers[0](brief(0, 0));
    await settle();

    expect(section()?.hidden).toBe(false);
  });

  it('keeps what its latest read said when an older one answers after it', async () => {
    const answers: ((b: Brief) => void)[] = [];
    mocks.meetingBrief.mockImplementation(() => new Promise<Brief>((r) => answers.push(r)));
    await page(planned('next', 60));
    mocks.handlers.get('steno://meetings')!();
    await settle();
    expect(answers).toHaveLength(2);
    answers[1](brief(1, 0));
    await settle();
    answers[0](brief(0, 0));
    await settle();

    expect(section()?.hidden).toBe(false);
    expect(section()?.textContent).toContain('Action 1');
  });

  it('reads the recall again once a summary changes, and not after it is gone', async () => {
    mocks.meetingBrief.mockResolvedValue(brief(0, 0, '- Who books the room?'));
    await page(planned('next', 60));
    mocks.meetingBrief.mockResolvedValue(brief(0, 0, '- Who sends the notes?'));
    mocks.handlers.get('steno://report')!();
    await settle();

    expect(section()?.textContent).toContain('Who sends the notes?');
    for (const c of components.splice(0)) await unmount(c);
    expect(mocks.offs).toContain('steno://report');
  });

  it('keeps what the read after a summary change said when an older one answers after it', async () => {
    const answers: ((b: Brief) => void)[] = [];
    mocks.meetingBrief.mockImplementation(() => new Promise<Brief>((r) => answers.push(r)));
    await page(planned('next', 60));
    mocks.handlers.get('steno://report')!();
    await settle();
    expect(answers).toHaveLength(2);
    answers[1](brief(1, 0));
    await settle();
    answers[0](brief(0, 0));
    await settle();

    expect(section()?.textContent).toContain('Action 1');
  });

  it('separates the owner of an action from its text', async () => {
    mocks.meetingBrief.mockResolvedValue({ ...brief(1, 0), actions: [{ ...action(1), owner: 'Camille' }] });
    await page(planned('next', 60));

    expect(section()?.textContent).toContain('Camille — Action 1');
  });

  /** The brief of two open actions: one of the meeting recalled, one of an older one. */
  const twoWeeks = (): Brief => ({
    ...brief(1, 0),
    actions: [action(1), { ...action(2), meeting_id: 'w0', meeting_title: 'Weekly w0', meeting_started_at: '2026-12-03T10:00:00' }],
  });
  const actionRows = () => [...section()!.querySelectorAll('ul.items li')].map((li) => li.textContent?.replace(/\s+/g, ' ').trim());

  it('says which meeting an action comes from, when it is not the one recalled', async () => {
    mocks.meetingBrief.mockResolvedValue(twoWeeks());
    await page(planned('next', 60));

    expect(actionRows()).toEqual(['Action 1', 'Action 2 Vient de : Weekly w0 · Jeudi 3 décembre']);
    expect(section()?.querySelector('a[href="#/meetings/w0"]')?.textContent).toBe('Weekly w0');
    expect(section()?.textContent).toContain('Depuis la dernière réunion :');
  });

  it.each([
    ['fr', 'Dernière réunion avec les mêmes invités :'],
    ['en', 'Last meeting with the same guests:'],
  ] as const)('%s: says when the meeting was found by its invited people', async (lang, text) => {
    i18n.lang = lang;
    mocks.meetingBrief.mockResolvedValue({ ...brief(1, 0), same_invitees: true });
    await page(planned('next', 60));

    expect(target.querySelector('.since')?.textContent?.replace(/\s+/g, ' ')).toContain(`${text} Weekly w1`);
  });

  it('keeps the brief of a project as it was, whichever meeting an action comes from', async () => {
    mocks.projectBrief.mockResolvedValue(twoWeeks());
    await page(planned('next', 60, 7));

    expect(actionRows()).toEqual(['Action 1', 'Action 2']);
    expect(section()?.textContent).toContain('Depuis la dernière réunion :');
  });

  it('keeps the brief of the project of a meeting that has one', async () => {
    mocks.projectBrief.mockResolvedValue(brief(1, 0));
    await page(planned('next', 60, 7));

    expect(mocks.projectBrief).toHaveBeenCalledWith(7, 'next');
    expect(mocks.meetingBrief).not.toHaveBeenCalled();
    expect(section()?.textContent).toContain('Brief du projet');
  });
});
