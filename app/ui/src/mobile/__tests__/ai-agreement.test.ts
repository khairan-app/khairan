// Which AIs the user let read their meetings, each named before the first time, who is told, and what they take back.
import { beforeEach, describe, expect, test, vi } from 'vitest';
import type { DeviceSyncAi } from '../../lib/types';

const phone = vi.hoisted(() => ({ answer: true, said: [] as string[], told: [] as unknown[], fails: false, sync: { status: null as unknown } }));
vi.mock('../../lib/ui.svelte', () => ({ confirmDialog: (o: { message: string }) => (phone.said.push(o.message), Promise.resolve(phone.answer)) }));
vi.mock('../native', () => ({
  agreeToAi: (ais: unknown) => (phone.fails ? Promise.reject(new Error('no room left')) : (phone.told.push(ais), Promise.resolve())),
}));
vi.mock('../sync.svelte', () => ({ sync: phone.sync }));

const CLAUDE = { name: 'Claude Code', company: 'Anthropic' };
const CODEX = { name: 'Codex', company: 'OpenAI' };
const GEMINI = { name: 'Gemini CLI', company: 'Google' };
const OPENCODE = { name: 'OpenCode' };

type Computer = { name?: string; answers?: boolean; report?: DeviceSyncAi[]; question?: DeviceSyncAi[] };
/** The computers this phone is linked to, and the AIs of each. */
const linked = (...computers: Computer[]) => {
  const devices = computers.map(({ name = 'MacBook de Camille', answers = true, report = [], question = report }) => ({ name, type: 'computer', answers, ai: { report, question } }));
  phone.sync.status = { paused: null, direct: { on: true }, space: null, devices: [...devices, { name: 'iPad de Camille', type: 'phone', answers: false, ai: { report: [], question: [] } }] };
};

let page: typeof import('../aiAgreement.svelte');
/** The app is closed, then opened again. */
const opens = async (lang: 'fr' | 'en' = 'fr') => {
  vi.resetModules();
  (await import('../../lib/i18n.svelte')).setLang(lang);
  page = await import('../aiAgreement.svelte');
};
const ask = (use: 'report' | 'question' = 'question') => page.agree(use, 'Poser la question');
beforeEach(async () => {
  localStorage.clear();
  Object.assign(phone, { answer: true, said: [], told: [], fails: false });
  linked({ report: [CLAUDE] });
  await opens();
});

test('the user is asked once, and the app is told then and each time it opens', async () => {
  page.sayAgreed();
  expect([phone.told, page.agreedAis()]).toEqual([[], []]);
  expect(await ask()).toBe(true);
  expect([phone.told, page.agreedAis()]).toEqual([[[CLAUDE]], [CLAUDE]]);
  await opens();
  page.sayAgreed();
  expect([phone.told, page.agreedAis()]).toEqual([[[CLAUDE], [CLAUDE]], [CLAUDE]]);
  expect([await ask(), await ask('report')]).toEqual([true, true]);
  expect(phone.said).toHaveLength(1);
});

test('another AI is asked about when it is to read, and only then', async () => {
  linked({ report: [CODEX], question: [CLAUDE] });
  await ask('report');
  expect(page.agreedAis()).toEqual([CODEX]);
  await ask('question');
  expect([phone.said.length, page.agreedAis()]).toEqual([2, [CODEX, CLAUDE]]);
  // Chosen on the computer since.
  linked({ report: [CLAUDE] });
  expect([await ask('report'), phone.said.length]).toEqual([true, 2]);
  linked({ report: [CLAUDE, GEMINI] });
  phone.answer = false;
  expect([await ask('report'), phone.said.length]).toEqual([false, 3]);
  // Each of those that may read is named, the one they agreed to as well.
  expect(phone.said[2]).toContain('Claude Code ou Gemini CLI lira');
  expect([await ask('report'), phone.said.length, page.agreedAis()]).toEqual([false, 4, [CODEX, CLAUDE]]);
});

test('one that a computer does not name, or that is now of another company, is another one', async () => {
  linked({ report: [{}] });
  await ask();
  expect([await ask(), phone.said.length, page.agreedAis()]).toEqual([true, 1, [{}]]);
  linked({ report: [CLAUDE] });
  await ask();
  linked({ report: [{ ...CLAUDE, company: 'Brindille' }] });
  await ask();
  expect(phone.said).toHaveLength(3);
});

test('nothing is asked when what is read stays on the computer', async () => {
  linked({ report: [] });
  expect([await ask('report'), await ask('question')]).toEqual([true, true]);
  expect([phone.said, phone.told, page.agreedAis()]).toEqual([[], [], []]);
});

test('without a computer, the core says why; before the sync is known, nothing goes', async () => {
  linked();
  expect([await ask(), phone.said]).toEqual([true, []]);
  phone.sync.status = null;
  expect([await ask(), phone.said]).toEqual([false, []]);
});

test('a no is told to nobody', async () => {
  phone.answer = false;
  expect(await ask()).toBe(false);
  page.sayAgreed();
  expect([phone.said.length, phone.told, page.agreedAis()]).toEqual([1, [], []]);
});

test('a page that keeps nothing asks each time, and its yes is for that time only', async () => {
  const kept = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('no storage');
  });
  expect([await ask(), await ask()]).toEqual([true, true]);
  kept.mockRestore();
  expect([phone.said.length, phone.told, page.agreedAis()]).toEqual([2, [], []]);
});

test('taken back, the app is told and the user is asked again, now and once it is opened again', async () => {
  await ask();
  await page.withdraw();
  expect([phone.told, page.agreedAis()]).toEqual([[[CLAUDE], []], []]);
  page.sayAgreed();
  await opens();
  page.sayAgreed();
  expect([phone.told, page.agreedAis()]).toEqual([[[CLAUDE], []], []]);
  phone.answer = false;
  expect([await ask(), phone.said.length]).toEqual([false, 2]);
});

test('an app that could not take it back changes nothing: the page does not say otherwise', async () => {
  await ask();
  phone.fails = true;
  await expect(page.withdraw()).rejects.toThrow('no room left');
  expect(page.agreedAis()).toEqual([CLAUDE]);
  await opens();
  expect(page.agreedAis()).toEqual([CLAUDE]);
});

test('an agreement given before the AIs were named, or that cannot be read, is asked for again', async () => {
  for (const kept of ['1', '{', '"Codex"', 'null']) {
    localStorage.setItem('khairan.phone.ai.agreed', kept);
    await opens();
    page.sayAgreed();
    expect([page.agreedAis(), phone.told], kept).toEqual([[], []]);
    phone.said = [];
    phone.answer = false;
    expect([await ask(), phone.said.length], kept).toEqual([false, 1]);
  }
});

describe('what the user reads', () => {
  const said = async (use: 'report' | 'question' = 'question') => {
    phone.said = [];
    phone.answer = false;
    await ask(use);
    return phone.said[0];
  };
  const REST = 'Le son et ce qui est confidentiel ne partent jamais. Khairan ne vous le redemandera que pour une autre IA.';
  const READS = 'vos questions, le texte de cette réunion, vos notes et, si besoin, vos autres réunions et ce que vous lui laissez lire sur cet ordinateur.';
  const UNLESS_LOCAL = 'Ce qui est lu est envoyé à l’entreprise qui propose cette IA, sauf si c’est une IA locale.';

  test('the AI, its company, what it reads and where', async () => {
    expect(await said()).toBe(`Sur « MacBook de Camille », Claude Code lira ${READS}\nCe qui est lu est envoyé à l’entreprise qui propose cette IA : Anthropic.\n${REST}`);
  });

  test('each of those that may read, and each company once', async () => {
    linked({ report: [CODEX, GEMINI, { name: 'Antigravity', company: 'Google' }] });
    expect(await said()).toBe(
      `Sur « MacBook de Camille », Codex, Gemini CLI ou Antigravity lira ${READS}\nCe qui est lu est envoyé à l’entreprise qui propose cette IA : OpenAI ou Google.\n${REST}`,
    );
  });

  test('one that goes by its own settings, and one without a name', async () => {
    linked({ report: [OPENCODE] });
    expect(await said()).toBe(`Sur « MacBook de Camille », OpenCode lira ${READS}\n${UNLESS_LOCAL}\n${REST}`);
    linked({ report: [CODEX, OPENCODE, {}] });
    expect(await said()).toContain('Sur « MacBook de Camille », Codex (OpenAI), OpenCode ou une autre IA lira vos questions');
    linked({ report: [{}] });
    expect(await said()).toBe(`Sur « MacBook de Camille », l’IA choisie lira ${READS}\n${UNLESS_LOCAL}\n${REST}`);
  });

  test('in English', async () => {
    await opens('en');
    linked({ report: [CODEX, GEMINI] });
    expect(await said()).toBe(
      'On “MacBook de Camille”, Codex or Gemini CLI will read your questions, the text of this meeting, your notes and, if needed, your other meetings and what you let it read on that computer.\n'
        + 'What is read is sent to the company that provides this AI: OpenAI or Google.\nThe sound and anything confidential never leave. Khairan will ask you again only for another AI.',
    );
    linked({ report: [CODEX, {}] });
    expect(await said()).toContain('On “MacBook de Camille”, Codex (OpenAI) or another AI will read your questions');
  });

  test('those of each computer it may go to', async () => {
    linked({ report: [CLAUDE] }, { name: 'Ordinateur du bureau', report: [CLAUDE, CODEX] });
    expect(await said('report')).toContain('Sur l’un de vos ordinateurs, Claude Code ou Codex lira vos questions');
    // The first keeps what it reads, or answers none.
    linked({ report: [], question: [] }, { name: 'Ordinateur du bureau', report: [CODEX] });
    expect(await said('report')).toContain('Sur « Ordinateur du bureau », Codex lira vos questions');
    linked({ report: [CLAUDE], answers: false }, { name: 'Ordinateur du bureau', report: [CODEX] });
    expect(await said('question')).toContain('Sur « Ordinateur du bureau », Codex lira vos questions');
    expect(await said('report')).toContain('Sur l’un de vos ordinateurs, Claude Code ou Codex lira');
    // Its own AI answers there, and another one writes its summaries.
    linked({ report: [CODEX], question: [] });
    expect([await said('question'), await said('report')]).toEqual([undefined, expect.stringContaining('Codex lira')]);
  });
});
