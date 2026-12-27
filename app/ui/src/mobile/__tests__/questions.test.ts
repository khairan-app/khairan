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
  agreement: [] as (string | undefined)[],
  toasts: [] as { text: string; kind: string; see: () => void }[],
  errors: [] as unknown[],
  shown: [] as string[][],
  felt: 0,
  said: [] as unknown[],
  rec: { open: false } as { open: boolean; meeting?: { id: string } },
  parts: { one: 'notes', beside: 'notes' },
  layout: { two: false },
  sync: { answerer: { name: 'MacBook de Camille' } as { name: string } | null },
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
  },
  onEvent: (_: string, f: (q: unknown) => void) => ((phone.told = f), () => (phone.told = () => {})),
}));
vi.mock('../../lib/ui.svelte', () => ({
  toast: (text: string, kind: string, o: { action: { run: () => void } }) => phone.toasts.push({ text, kind, see: o.action.run }),
  toastError: (e: unknown) => phone.errors.push(e),
}));
vi.mock('../aiAgreement.svelte', () => ({ agree: (message: string | undefined) => (phone.agreement.push(message), Promise.resolve(phone.agrees)) }));
vi.mock('../native', () => ({ askQuestion: (_: string, question: string) => (phone.asked.push(question), phone.answers(question)), feel: () => phone.felt++ }));
vi.mock('../recording.svelte', () => ({ rec: phone.rec, parts: phone.parts }));
vi.mock('../room.svelte', () => ({ layout: phone.layout }));
vi.mock('../sync.svelte', () => ({ sync: phone.sync }));
vi.mock('../touched', () => ({ showAnswer: (...of: string[]) => Promise.resolve(void phone.shown.push(of)) }));

import { push, resetNavigation } from '../nav.svelte';
import { ask, draftOf, followQuestions, isUnseen, questionsOf, readMeeting, seen, sentenceAt, setDraft } from '../questions.svelte';

/** Another meeting each time: what is known of one stays. */
let meeting = '';
let n = 0;
let stop = () => {};
beforeEach(() => {
  meeting = `m${++n}`;
  Object.assign(phone, { reads: [], asked: [], agrees: true, agreement: [], toasts: [], errors: [], shown: [], felt: 0, said: [], visible: 'visible' });
  phone.answers = () => Promise.reject(new Error('unexpected'));
  phone.rec.open = false;
  delete phone.rec.meeting;
  Object.assign(phone.parts, { one: 'notes', beside: 'notes' });
  phone.layout.two = false;
  phone.sync.answerer = { name: 'MacBook de Camille' };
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
    phone.toasts[0].see();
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
    expect(isUnseen(meeting)).toBe(true);
    expect(phone.toasts).toHaveLength(1);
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
  it('puts the question once the user agreed to the AI of that computer', async () => {
    phone.answers = (text) => Promise.resolve(q(text, 'queued'));
    phone.agrees = false;
    expect(await ask(meeting, 'Combien ?')).toBe(false);
    expect(phone.asked).toEqual([]);
    phone.agrees = true;
    expect(await ask(meeting, '  Combien ?\n')).toBe(true);
    expect(phone.asked).toEqual(['Combien ?']);
    expect(phone.agreement[1]).toMatch(/^L’IA choisie sur « MacBook de Camille » lira votre question/);
    expect(shows()).toEqual(['Combien ? queued']);
  });

  it('has no AI to speak of without a computer that answers', async () => {
    phone.sync.answerer = null;
    phone.agrees = false;
    expect(await ask(meeting, 'Combien ?')).toBe(false);
    expect(phone.agreement).toEqual([undefined]);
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
