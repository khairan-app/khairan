// The questions put to the computer, as the pages show them: what the core says last is what is shown, and an answer is told where it is
// not in sight.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Request } from '../../lib/types';

const phone = vi.hoisted(() => ({
  /** What the core is asked, answered by hand. */
  reads: [] as { id: string; gives: (requests: unknown[]) => Promise<void> }[],
  told: (_: unknown) => {},
  asked: [] as string[],
  answers: (() => Promise.reject(new Error('unexpected'))) as (question: string) => Promise<unknown>,
  agrees: true,
  /** The computers whose AIs the user agreed to, by the name of each. */
  agreement: [] as string[][],
  toasts: [] as { text: string; kind: string; see?: () => void }[],
  /** Those closed before their time, the first being 1. */
  closed: [] as number[],
  errors: [] as unknown[],
  shown: [] as string[][],
  felt: 0,
  said: [] as unknown[],
  rec: { open: false } as { open: boolean; meeting?: { id: string } },
  parts: { one: 'notes', beside: 'notes' },
  layout: { two: false },
  visible: 'visible',
}));
vi.mock('../../lib/api', () => ({
  api: {
    getMeeting: (id: string) =>
      new Promise((done) => {
        phone.reads.push({ id, gives: async (requests) => (done({ id, requests }), void (await new Promise((next) => setTimeout(next)))) });
      }),
    getTranscript: () => Promise.resolve(phone.said),
    cancelRequest: () => Promise.resolve(),
    deviceSyncWaiting: () => Promise.resolve(null),
  },
  onEvent: (_: string, f: (q: unknown) => void) => ((phone.told = f), () => (phone.told = () => {})),
}));
vi.mock('../../lib/ui.svelte', () => ({
  toast: (text: string, kind: string, o?: { action: { run: () => void } }) => phone.toasts.push({ text, kind, see: o?.action.run }),
  dismissToast: (id: number) => phone.closed.push(id),
  toastError: (e: unknown) => phone.errors.push(e),
}));
vi.mock('../aiAgreement.svelte', () => ({
  agree: (_: 'question', __: string, computers: { name: string }[]) => (phone.agreement.push(computers.map((d) => d.name)), Promise.resolve(phone.agrees)),
}));
vi.mock('../native', () => ({
  askQuestion: (_: string, question: string) => (phone.asked.push(question), phone.answers(question)),
  askElsewhere: (meeting: string, question: string) => (phone.asked.push(`${question} (there: ${meeting})`), phone.answers(question)),
  askedElsewhere: (id: string) =>
    new Promise((done) => {
      phone.reads.push({ id: `there: ${id}`, gives: async (requests) => (done(requests), void (await new Promise((next) => setTimeout(next)))) });
    }),
  feel: () => phone.felt++,
}));
vi.mock('../recording.svelte', () => ({ rec: phone.rec, parts: phone.parts }));
vi.mock('../room.svelte', () => ({ layout: phone.layout }));
vi.mock('../touched', () => ({ showAnswer: (...of: string[]) => Promise.resolve(void phone.shown.push(of)) }));

import { listening } from '../listening.svelte';
import { push, resetNavigation } from '../nav.svelte';
import { ask, draftOf, followQuestions, isUnseen, newsOf, questionsOf, readElsewhere, readMeeting, seen, sentenceAt, setDraft } from '../questions.svelte';
import { putSync } from '../sync.svelte';
import { laptop, status, there } from './linked';

/** Another meeting each time: what is known of one stays. */
let meeting = '';
let n = 0;
let stop = () => {};
beforeEach(() => {
  meeting = `m${++n}`;
  Object.assign(phone, { reads: [], asked: [], agrees: true, agreement: [], toasts: [], closed: [], errors: [], shown: [], felt: 0, said: [], visible: 'visible' });
  phone.answers = () => Promise.reject(new Error('unexpected'));
  phone.rec.open = false;
  delete phone.rec.meeting;
  Object.assign(phone.parts, { one: 'notes', beside: 'notes' });
  phone.layout.two = false;
  listening.open = null;
  putSync(status());
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => phone.visible });
  resetNavigation();
  stop = followQuestions();
});
afterEach(() => stop());

const q = (id: string, status: Request['status'], o: Partial<Request> = {}): Request => ({ id: `${meeting}-${id}`, meeting_id: meeting, query: id, status, ...o }) as Request;
const shows = () => questionsOf(meeting).map((x) => `${x.query} ${x.status}`);
/** Reads the meeting: what the core answers is said later. */
function reads(): (...requests: Request[]) => Promise<void> {
  void readMeeting(meeting);
  const read = phone.reads.at(-1)!;
  return (...requests) => read.gives(requests);
}

describe('what the core says last is what is shown', () => {
  it('whatever was being read meanwhile', async () => {
    await reads()(q('Combien ?', 'queued'));
    const slow = reads();
    phone.told(q('Combien ?', 'done'));
    await slow(q('Combien ?', 'running'));
    expect(shows()).toEqual(['Combien ? done']);
    await reads()(q('Combien ?', 'done', { answer_md: 'Trois.' }));
    expect(questionsOf(meeting)[0].answer_md).toBe('Trois.');
  });

  it('when two readings cross', async () => {
    const first = reads();
    const second = reads();
    await second(q('Combien ?', 'running'));
    await first(q('Combien ?', 'queued'));
    expect(shows()).toEqual(['Combien ? running']);
  });

  it('and a question put while the meeting was being read stays', async () => {
    await reads()(q('Hier ?', 'done'));
    const slow = reads();
    phone.told(q('Combien ?', 'queued'));
    await slow();
    expect(shows()).toEqual(['Combien ? queued']);
    // Gone since: the meeting was emptied of it on this phone.
    await reads()();
    expect(shows()).toEqual([]);
  });

  it('about the meeting it was asked in', async () => {
    phone.told(q('Ailleurs ?', 'queued', { meeting_id: `${meeting}-autre` }));
    phone.told(q('Nulle part ?', 'queued', { meeting_id: null }));
    expect(shows()).toEqual([]);
  });
});

it('shows them as they were asked, without those taken back nor those asked again since', async () => {
  await reads()(q('1', 'done'), q('2', 'cancelled'), q('3', 'error'), q('4', 'refused', { query: '3' }), q('5', 'queued', { query: '3' }), q('6', 'error'));
  expect(shows()).toEqual(['1 done', '3 queued', '6 error']);
});

describe('an answer', () => {
  const comes = async (as: Request['status'] = 'done') => {
    await reads()(q('Combien ?', 'running'));
    phone.told(q('Combien ?', as));
  };

  it('is told on the other pages, with the way to it', async () => {
    await comes();
    expect(phone.toasts.map(({ text, kind }) => [text, kind])).toEqual([['Réponse prête', 'ok']]);
    phone.toasts[0].see!();
    expect(phone.shown).toEqual([[meeting, `${meeting}-Combien ?`]]);
    expect(phone.felt).toBe(1);
  });

  it('is told once, and not again when the meeting is read', async () => {
    await comes();
    phone.told(q('Combien ?', 'done'));
    await reads()(q('Combien ?', 'done'));
    expect(phone.toasts).toHaveLength(1);
  });

  it('is told too when there is none, but not when the question was taken back', async () => {
    await comes('refused');
    expect(phone.toasts.map(({ text, kind }) => [text, kind])).toEqual([['Question restée sans réponse', 'err']]);
    phone.told(q('Pourquoi ?', 'cancelled'));
    expect(phone.toasts).toHaveLength(1);
  });

  it('of another day is not news', async () => {
    await reads()(q('Combien ?', 'done'));
    expect(phone.toasts).toEqual([]);
    expect(phone.felt).toBe(0);
  });

  it('is news when nothing was known of the question yet', () => {
    phone.told(q('Combien ?', 'done'));
    expect(phone.toasts).toHaveLength(1);
  });

  it('is not told on the page that shows it', async () => {
    push({ kind: 'meeting', id: meeting });
    await comes();
    expect(phone.toasts).toEqual([]);
    expect(phone.felt).toBe(1);
    // The recording of another meeting is above that page.
    phone.rec.open = true;
    phone.told(q('Pourquoi ?', 'done'));
    expect(phone.toasts).toHaveLength(1);
  });

  it('has a dot on « Demander » while the notes of the recording are looked at, until it is seen', async () => {
    phone.rec.meeting = { id: meeting };
    phone.rec.open = true;
    await comes();
    expect(isUnseen(meeting)).toBe(true);
    expect(phone.toasts).toEqual([]);
    seen(meeting);
    expect(isUnseen(meeting)).toBe(false);
    expect(newsOf(meeting)).toBe(null);
  });

  it('is news for longer than the word that there is none', async () => {
    phone.rec.meeting = { id: meeting };
    phone.rec.open = true;
    await comes('error');
    expect(newsOf(meeting)).toEqual({ text: 'Question restée sans réponse', failed: true });
    phone.told(q('Quand ?', 'done'));
    expect(newsOf(meeting)).toEqual({ text: 'Réponse prête', failed: false });
    phone.told(q('Qui ?', 'refused'));
    expect(newsOf(meeting)).toEqual({ text: 'Réponse prête', failed: false });
  });

  it.each([
    ['alone', false, { one: 'ask', beside: 'notes' }],
    ['beside what is said', true, { one: 'text', beside: 'ask' }],
  ] as const)('has none when « Demander » is shown, %s', async (_, two, parts) => {
    phone.rec.meeting = { id: meeting };
    phone.rec.open = true;
    phone.layout.two = two;
    Object.assign(phone.parts, parts);
    await comes();
    expect(isUnseen(meeting)).toBe(false);
    expect(phone.toasts).toEqual([]);
  });

  it('has both once the recording is reduced', async () => {
    phone.rec.meeting = { id: meeting };
    phone.parts.one = 'ask';
    await comes();
    phone.told(q('Quand ?', 'error'));
    expect(isUnseen(meeting)).toBe(true);
    expect(phone.toasts).toHaveLength(2);
    expect(phone.closed).toEqual([]);
    // The recording is opened again: what it shows is not told above it.
    seen(meeting);
    expect(phone.closed).toEqual([1, 2]);
    seen(meeting);
    expect(phone.closed).toHaveLength(2);
  });

  it('is told by the phone while Khairan is out of sight', async () => {
    phone.visible = 'hidden';
    phone.rec.meeting = { id: meeting };
    await comes();
    expect(phone.toasts).toEqual([]);
    expect(phone.felt).toBe(0);
    expect(isUnseen(meeting)).toBe(true);
  });
});

describe('asking', () => {
  it('puts the question once the user agreed to the AIs that may answer it', async () => {
    phone.answers = (text) => Promise.resolve(q(text, 'queued'));
    phone.agrees = false;
    expect(await ask(meeting, 'Combien ?')).toBe(false);
    expect(phone.asked).toEqual([]);
    phone.agrees = true;
    expect(await ask(meeting, '  Combien ?\n')).toBe(true);
    expect(phone.asked).toEqual(['Combien ?']);
    expect(phone.agreement).toEqual([['MacBook de Camille'], ['MacBook de Camille']]);
    expect(shows()).toEqual(['Combien ? queued']);
  });

  it('does not take the same touch twice, nor nothing', async () => {
    let done = (_: unknown) => {};
    phone.answers = () => new Promise((put) => (done = put));
    const first = ask(meeting, 'Combien ?');
    expect(await ask(meeting, 'Combien ?')).toBe(false);
    await vi.waitFor(() => expect(phone.asked).toHaveLength(1));
    done(q('Combien ?', 'queued'));
    expect(await first).toBe(true);
    expect(await ask(meeting, ' \n ')).toBe(false);
    expect(phone.asked).toEqual(['Combien ?']);
  });

  it('says why it was refused, and may be tried again', async () => {
    phone.answers = () => Promise.reject(new Error('question trop longue'));
    expect(await ask(meeting, 'Combien ?')).toBe(false);
    expect(phone.errors.map(String)).toEqual(['Error: question trop longue']);
    expect(shows()).toEqual([]);
    phone.answers = (text) => Promise.resolve(q(text, 'queued'));
    expect(await ask(meeting, 'Combien ?')).toBe(true);
  });

  it('shows an answer that was quicker than the question', async () => {
    phone.answers = (text) => {
      phone.told(q(text, 'done'));
      return Promise.resolve(q(text, 'queued'));
    };
    await ask(meeting, 'Combien ?');
    expect(shows()).toEqual(['Combien ? done']);
  });

  it('keeps what is typed for each meeting', () => {
    setDraft(meeting, 'Est-ce que');
    expect(draftOf(meeting)).toBe('Est-ce que');
    expect(draftOf(`${meeting}-autre`)).toBe('');
    setDraft(meeting, '');
    expect(draftOf(meeting)).toBe('');
  });
});

it('reads again what was waiting for an answer when the app comes back', async () => {
  await reads()(q('Combien ?', 'running'));
  phone.reads = [];
  phone.visible = 'hidden';
  document.dispatchEvent(new Event('visibilitychange'));
  expect(phone.reads).toEqual([]);
  phone.visible = 'visible';
  document.dispatchEvent(new Event('visibilitychange'));
  expect(phone.reads.filter((r) => r.id === meeting)).toHaveLength(1);
  await phone.reads.find((r) => r.id === meeting)!.gives([q('Combien ?', 'done')]);
  expect(phone.toasts).toHaveLength(1);
  phone.reads = [];
  document.dispatchEvent(new Event('visibilitychange'));
  expect(phone.reads.filter((r) => r.id === meeting)).toEqual([]);
});

it('finds the sentence a source names: the last one begun by then, among those that can be read', async () => {
  expect(await sentenceAt(meeting, 10)).toEqual([]);
  const said = (id: number, t0: number, o = {}) => ({ id, t0, is_echo: false, private: false, ...o });
  phone.said = [said(1, 4.2), said(2, 9.8), said(3, 10, { is_echo: true }), said(4, 10.9, { private: true }), said(5, 11)];
  expect(await sentenceAt(meeting, 10)).toEqual([2]);
  expect(await sentenceAt(meeting, 11)).toEqual([5]);
  expect(await sentenceAt(meeting, 3)).toEqual([1]);
});

describe('about a meeting that a computer has', () => {
  /** What the devices call it, and its id once it is on this phone. */
  let far = '';
  let here = '';
  const office = laptop({ id: 'bureau', name: 'Ordinateur du bureau' });
  const about = (id: string, as: Request['status'], o: Partial<Request> = {}) => q(id, as, { meeting_id: null, asked_about: far, ...o });
  const at = (meeting: string) => questionsOf(meeting).map((x) => `${x.query} ${x.status}`);
  const tell = (o: Parameters<typeof there>[1] = {}) => putSync(status({ devices: [office, laptop()], elsewhere: [there(far, o)] }));
  const comes = () => tell({ state: 'over', here });
  function readsThere(): (...requests: Request[]) => Promise<void> {
    void readElsewhere(far);
    const read = phone.reads.at(-1)!;
    return (...requests) => read.gives(requests);
  }
  beforeEach(() => {
    far = `${meeting}-far`;
    here = `${meeting}-here`;
    tell();
  });

  it('asks the computer that has it, by its name, and keeps the question with that meeting', async () => {
    phone.answers = (text) => Promise.resolve(about(text, 'queued'));
    expect(await ask(far, 'Combien ?')).toBe(true);
    expect(phone.asked).toEqual([`Combien ? (there: ${far})`]);
    expect(phone.agreement, 'the other one cannot answer').toEqual([['MacBook de Camille']]);
    expect(at(far)).toEqual(['Combien ? queued']);
    phone.told(about('Combien ?', 'running'));
    expect(at(far)).toEqual(['Combien ? running']);
  });

  it('says what was asked before, whatever is told meanwhile', async () => {
    const first = readsThere();
    const second = readsThere();
    expect(phone.reads.map((r) => r.id)).toEqual([`there: ${far}`, `there: ${far}`]);
    await second(about('Combien ?', 'done'), about('Quand ?', 'running'));
    await first(about('Combien ?', 'running'));
    expect(at(far)).toEqual(['Combien ? done', 'Quand ? running']);
    await readsThere()(about('Combien ?', 'done'));
    expect(at(far)).toEqual(['Combien ? done']);
    expect(phone.toasts, 'read, not told').toEqual([]);
  });

  it('goes with it when it comes: the questions, what is typed and the dot', async () => {
    await readsThere()(about('Combien ?', 'running'), about('Quand ?', 'done'));
    phone.told(about('Combien ?', 'done'));
    setDraft(far, 'Est-ce que');
    expect(isUnseen(far)).toBe(true);
    // The core tells of one before the state says that the meeting is here.
    phone.told(q('Quand ?', 'done', { meeting_id: here, answer_md: 'Jeudi.' }));
    phone.told(q('Qui ?', 'queued', { meeting_id: here }));
    comes();
    expect(at(here)).toEqual(['Combien ? done', 'Quand ? done', 'Qui ? queued']);
    expect(questionsOf(here)[1].answer_md).toBe('Jeudi.');
    expect([draftOf(here), isUnseen(here)]).toEqual(['Est-ce que', true]);
    expect([at(far), draftOf(far), isUnseen(far)]).toEqual([[], '', false]);
    // Told late, by the name it had.
    phone.told(about('Où ?', 'done'));
    expect(at(here).at(-1)).toBe('Où ? done');
    expect(at(far)).toEqual([]);
    comes();
    expect(at(here)).toHaveLength(4);
  });

  it('does not take the place of what is typed on the page of the meeting', () => {
    setDraft(far, 'Est-ce que');
    setDraft(here, 'Combien');
    comes();
    expect(draftOf(here)).toBe('Combien');
  });

  it('is asked on this phone once it came, also while the user was agreeing', async () => {
    phone.answers = (text) => Promise.resolve(q(text, 'queued', { meeting_id: here }));
    const asked = ask(far, 'Combien ?');
    comes();
    expect(await asked).toBe(true);
    expect(await ask(here, 'Quand ?')).toBe(true);
    expect(phone.asked).toEqual(['Combien ?', 'Quand ?']);
    // Any computer answers then: their AIs are agreed to as well.
    const both = ['Ordinateur du bureau', 'MacBook de Camille'];
    expect(phone.agreement).toEqual([['MacBook de Camille'], both, both]);
    expect(at(here)).toEqual(['Combien ? queued', 'Quand ? queued']);
  });

  it('is not asked when it came meanwhile and the user does not agree to the AIs of the others', async () => {
    const asked = ask(far, 'Combien ?');
    comes();
    phone.agrees = false;
    expect(await asked).toBe(false);
    expect(phone.agreement).toHaveLength(2);
    expect([phone.asked, phone.errors]).toEqual([[], []]);
  });

  it('is read under the name it has by then', async () => {
    const slow = readsThere();
    comes();
    await slow(about('Combien ?', 'done'));
    expect(at(here)).toEqual(['Combien ? done']);
    expect(at(far)).toEqual([]);
  });

  it('leaves nothing when it is gone, and what is told after is not kept', async () => {
    await readsThere()(about('Combien ?', 'running'));
    phone.told(about('Combien ?', 'done'));
    setDraft(far, 'Est-ce que');
    putSync(status());
    expect([at(far), draftOf(far), isUnseen(far)]).toEqual([[], '', false]);
    phone.told(about('Quand ?', 'done'));
    putSync(status());
    expect(at(far)).toEqual([]);
  });

  it('has its answer told, with the way to it and a dot on its card', () => {
    phone.told(about('Combien ?', 'done'));
    expect(phone.toasts.map((x) => x.text)).toEqual(['Réponse prête']);
    expect(isUnseen(far)).toBe(true);
    phone.toasts[0].see!();
    expect(phone.shown).toEqual([[far, `${meeting}-Combien ?`]]);
    // Touched once the meeting came.
    comes();
    phone.toasts[0].see!();
    expect(phone.shown[1]).toEqual([here, `${meeting}-Combien ?`]);
    expect(phone.closed).toEqual([]);
    seen(here);
    expect(phone.closed).toEqual([1]);
  });

  it('has its answer told no more once it is gone', () => {
    phone.told(about('Combien ?', 'done'));
    putSync(status());
    expect(phone.closed).toEqual([1]);
  });

  it('that comes says the best of what was told of it, there and here', () => {
    phone.told(about('Combien ?', 'error'));
    comes();
    expect(newsOf(here)).toEqual({ text: 'Question restée sans réponse', failed: true });
    tell();
    phone.told(about('Quand ?', 'done'));
    phone.told(about('Qui ?', 'error'));
    comes();
    expect(newsOf(here)).toEqual({ text: 'Réponse prête', failed: false });
  });

  it('has its answer told nowhere else than on its own screen, when that one is seen', () => {
    listening.open = far;
    phone.told(about('Combien ?', 'done'));
    expect(phone.toasts).toEqual([]);
    expect(isUnseen(far)).toBe(false);
    expect(phone.felt).toBe(1);
    comes();
    phone.told(q('Quand ?', 'done', { meeting_id: here }));
    expect(phone.toasts, 'it came: the same screen').toEqual([]);
    // The recording is above it.
    phone.rec.open = true;
    phone.told(q('Qui ?', 'done', { meeting_id: here }));
    expect(phone.toasts).toHaveLength(1);
  });

  it('reads again what was waiting when the app comes back', async () => {
    await readsThere()(about('Combien ?', 'running'));
    phone.reads = [];
    document.dispatchEvent(new Event('visibilitychange'));
    expect(phone.reads.filter((r) => r.id.includes(meeting)).map((r) => r.id)).toEqual([`there: ${far}`]);
    await phone.reads.find((r) => r.id === `there: ${far}`)!.gives([about('Combien ?', 'done')]);
    expect(phone.toasts).toHaveLength(1);
  });
});
