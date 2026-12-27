// What is touched outside the app leads where it says, whatever the app was showing, also when the touch started it.
import { beforeEach, expect, it, vi } from 'vitest';
import type { Meeting, Request, UpcomingEvent } from '../../lib/types';
import type { Opened } from '../native';

const event = { id: 'e1', title: 'Atelier Brindille', start: '2026-12-24T22:20:00+01:00', meeting_id: null } as unknown as UpcomingEvent;
const planned = { id: 'm1', title: 'Revue du stock', started_at: '2026-12-25T09:00:00+01:00', confidential: false } as unknown as Meeting;
const secret = { ...planned, id: 'm2', started_at: '2026-12-25T11:00:00+01:00', confidential: true } as Meeting;
const phone = vi.hoisted(() => ({
  read: 0,
  asked: 0,
  events: [] as unknown[],
  planned: [] as unknown[],
  live: null as unknown,
  touched: null as unknown,
  look: () => {},
  rec: { open: false } as { open: boolean; meeting?: { id: string } },
  part: 'notes',
  started: [] as unknown[],
  starts: 'started',
  /** What was asked about the meeting that a computer has. */
  there: [] as unknown[],
  said: [] as string[],
}));
vi.mock('../../lib/api', () => ({
  api: {
    liveState: () => Promise.resolve({ meeting: phone.live }),
    upcoming: () => Promise.resolve({ planned: phone.planned, events: phone.events }),
    deviceSyncWaiting: () => Promise.resolve(null),
  },
}));
vi.mock('../../lib/ui.svelte', () => ({ toast: (text: string) => phone.said.push(text) }));
vi.mock('../native', () => ({
  askedElsewhere: (meeting: string) => Promise.resolve(meeting === 'u1' ? phone.there : []),
  onOpened: (look: () => void) => ((phone.look = look), () => {}),
  takeOpened: () => {
    const it = phone.touched;
    phone.touched = null;
    return Promise.resolve(it);
  },
}));
vi.mock('../phoneCalendar.svelte', () => ({
  refreshCalendar: () => {
    phone.read++;
    phone.events = [event];
    return Promise.resolve();
  },
  showCalendar: () => Promise.resolve(void phone.asked++),
}));
vi.mock('../recording.svelte', () => ({
  rec: phone.rec,
  showPart: (part: string) => (phone.part = part),
  startRecording: (o: unknown) => (phone.started.push(o), Promise.resolve(phone.starts)),
}));

import { listening } from '../listening.svelte';
import { nav, openLayer, push, resetNavigation, type Page } from '../nav.svelte';
import { sheets } from '../sheets.svelte';
import { putSync } from '../sync.svelte';
import { followTouched, showAnswer } from '../touched';
import { status, there } from './linked';

beforeEach(() => {
  resetNavigation();
  sheets.record = null;
  Object.assign(phone, { read: 0, asked: 0, events: [event], planned: [planned, secret], live: null, touched: null, started: [], starts: 'started', there: [], said: [] });
  Object.assign(phone.rec, { open: false, meeting: undefined });
  phone.part = 'notes';
  listening.open = null;
  putSync(status());
  followTouched();
});

const pages = () => nav.piles[nav.tab].map((e) => e.page);
async function touch(open: Opened['open'], id: string | null = null) {
  phone.touched = { open, id } satisfies Opened;
  phone.look();
  await new Promise((done) => setTimeout(done));
}

it('opens « Avant » with its meeting chosen', async () => {
  for (const [id, chosen] of [
    ['e1', { event }],
    ['event:e1', { event }],
    ['m1', { meeting: planned }],
    ['meeting:m1', { meeting: planned }],
    [`secret:${Date.parse(secret.started_at) / 1000}`, { meeting: secret }],
    [`secret:${Date.parse(event.start) / 1000}`, { event }],
    [null, {}],
  ] as const) {
    await touch('before', id);
    expect(sheets.record, String(id)).toEqual(chosen);
  }
  expect(phone.read, 'the calendar is known already').toBe(0);
});

it('reads the calendar first when the app has just started and does not know the meeting', async () => {
  phone.events = [];
  await touch('before', 'event:e1');
  expect(sheets.record).toEqual({ event });
  expect(phone.read).toBe(1);
});

it('shows the recording that goes on instead of « Avant »', async () => {
  phone.live = { id: 'm9' };
  await touch('before', 'meeting:m1');
  expect([phone.rec.open, sheets.record]).toEqual([true, null]);
  phone.rec.open = false;
  await touch('recording');
  expect(phone.rec.open).toBe(true);
  phone.rec.open = false;
  await touch('meeting', 'm1');
  expect([phone.rec.open, pages()]).toEqual([false, [{ kind: 'meeting', id: 'm1' }]]);
});

it('starts what the watch asked, with the microphone of this phone', async () => {
  await touch('start', 'event:e1');
  await touch('start', `secret:${Date.parse(secret.started_at) / 1000}`);
  await touch('start');
  expect(phone.started).toEqual([
    { meeting: undefined, event, title: 'Atelier Brindille', project: null, confidential: false },
    { meeting: secret, event: undefined, title: 'Revue du stock', project: null, confidential: true },
    { meeting: undefined, event: undefined, title: '', project: null, confidential: false },
  ]);
  expect(sheets.record).toBeNull();
  // The user refused the microphone: the sheet says what to do.
  phone.starts = 'denied';
  await touch('start', 'event:e1');
  expect(sheets.record).toEqual({ event });
  // It records already.
  phone.live = { id: 'm9' };
  await touch('start', 'event:e1');
  expect([phone.started.length, phone.rec.open]).toEqual([4, true]);
});

it('closes what is above the page, and keeps the page with what is typed in it', async () => {
  const typed: Page = { kind: 'note', id: 7 };
  push(typed);
  const closed = [vi.fn(), vi.fn()];
  const off = closed.map((close) => openLayer(close));
  await touch('list');
  expect(closed.map((c) => c.mock.calls.length)).toEqual([1, 1]);
  expect(pages()).toEqual([typed, { kind: 'note', id: null, start: 'list' }]);
  for (const o of off) o();
});

it('shows an answer on the page of its meeting, or in the recording that goes on', async () => {
  await touch('meeting', 'answer:req-4:daily-cygne');
  expect(pages()).toEqual([{ kind: 'meeting', id: 'daily-cygne', question: 'req-4' }]);
  // Another answer on the same meeting: no second page.
  await touch('meeting', 'answer:req-5:daily-cygne');
  expect(pages()).toEqual([{ kind: 'meeting', id: 'daily-cygne', question: 'req-5' }]);
  const closed = vi.fn();
  const off = openLayer(closed);
  phone.live = { id: 'm9' };
  await touch('meeting', 'answer:req-6:m9');
  expect([phone.rec.open, phone.part, closed.mock.calls.length, pages().length]).toEqual([true, 'ask', 1, 1]);
  off();
  // It is about another meeting than the one being recorded, which goes on behind.
  phone.rec.open = false;
  phone.part = 'notes';
  await touch('meeting', 'answer:req-7:m1');
  expect([phone.rec.open, phone.part, pages().at(-1)]).toEqual([false, 'notes', { kind: 'meeting', id: 'm1', question: 'req-7' }]);
});

it('shows an answer about a meeting that a computer has on the screen of that one, or on its page once it came', async () => {
  const closed = vi.fn();
  const off = openLayer(closed);
  phone.there = [{ id: 'req-1', meeting_id: null }, { id: 'req-2', meeting_id: null }] as Request[];
  await touch('meeting', 'answer:req-2:there:u1');
  expect([listening.open, closed.mock.calls.length, pages(), phone.said]).toEqual(['u1', 1, [], []]);
  off();
  listening.open = null;
  phone.there = [{ id: 'req-2', meeting_id: 'm1' }] as Request[];
  await touch('meeting', 'answer:req-2:there:u1');
  expect([listening.open, pages()]).toEqual([null, [{ kind: 'meeting', id: 'm1', question: 'req-2' }]]);
});

it('says that an answer is gone with its meeting', async () => {
  phone.there = [{ id: 'req-1', meeting_id: null }] as Request[];
  push({ kind: 'note', id: 7 });
  for (const gone of ['answer:req-9:there:u1', 'answer:req-1:there:u2']) {
    phone.said = [];
    await touch('meeting', gone);
    expect([listening.open, nav.tab, pages(), phone.said]).toEqual([null, 'today', [], ['Cette réponse n’est plus sur ce téléphone.']]);
  }
});

it('goes from « Voir » to the screen or to the page of the meeting', async () => {
  putSync(status({ elsewhere: [there('u1'), there('u2', { state: 'over', here: 'm2' })] }));
  await showAnswer('u1', 'req-1');
  expect([listening.open, pages()]).toEqual(['u1', []]);
  listening.open = null;
  await showAnswer('m2', 'req-1');
  expect([listening.open, pages()]).toEqual([null, [{ kind: 'meeting', id: 'm2', question: 'req-1' }]]);
});

it('leads to each place', async () => {
  await touch('new');
  await touch('new');
  expect(pages(), 'touched twice').toEqual([{ kind: 'note', id: null, start: 'write' }]);
  await touch('photo');
  expect(pages().at(-1)).toEqual({ kind: 'note', id: null, start: 'photo' });
  await touch('note', '12');
  expect(pages().at(-1)).toEqual({ kind: 'note', id: 12 });
  for (const tab of ['notes', 'actions'] as const) {
    await touch(tab);
    expect([nav.tab, pages()]).toEqual([tab, []]);
  }
  await touch('meeting', 'event:e1');
  expect([nav.tab, pages()], 'not a meeting of Khairan yet').toEqual(['today', []]);
  await touch('meeting', 'event:gone');
  expect(nav.tab).toBe('today');
  await touch('recording');
  expect([nav.tab, phone.rec.open], 'stopped since').toEqual(['today', false]);
  await touch('calendar');
  expect([nav.tab, phone.asked]).toEqual(['today', 1]);
});
