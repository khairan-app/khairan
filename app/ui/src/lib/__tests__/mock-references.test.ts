// References in notes (#1092): the fake backend finds and resolves targets and applies the
// confidentiality rule as the core does.
import { describe, expect, it } from 'vitest';
import type { LinkTarget, Memo, MeetingSummary, ResolvedLink } from '../types';
import { createMockBackend } from '../mock';

const fresh = () => createMockBackend();
const refuses = async (p: Promise<unknown>) => {
  try {
    await p;
  } catch (e) {
    return String(e);
  }
  throw new Error('expected a refusal');
};
const cite = (label: string, kind: string, target: string) => `Voir [${label}](steno:${kind}/${target}).`;

describe('mock find_link_targets', () => {
  it('finds « Daily CYGNE » by « daily cyg » and filters kinds', async () => {
    const b = fresh();
    const found = await b.invoke<LinkTarget[]>('find_link_targets', { query: 'daily cyg' });
    const daily = found.find((t) => t.kind === 'meeting' && t.title === 'Daily CYGNE');
    expect(daily).toBeTruthy();
    expect(daily?.confidential).toBe(false);
    expect(await b.invoke<LinkTarget[]>('find_link_targets', { query: 'daily cyg', kinds: ['note'] })).toEqual([]);
    expect(await b.invoke<LinkTarget[]>('find_link_targets', { query: 'daily cyg', kinds: [] })).toEqual([]);
    const folded = await b.invoke<LinkTarget[]>('find_link_targets', { query: 'DAILY  cygné', kinds: ['meeting'] });
    expect(folded.map((t) => t.target)).toContain(daily?.target);
    // Word prefixes only: no word starts with « ygn » (too short for a typo).
    expect(await b.invoke<LinkTarget[]>('find_link_targets', { query: 'ygn', kinds: ['meeting'] })).toEqual([]);
  });

  it('gives the wikilink name of a note only to a note of the same linked folder (#1279)', async () => {
    const b = fresh();
    await b.invoke('link_memo_folder', { dir: '/home/demo/Carnets/Zinc', projectId: 2 });
    const make = async (title: string, projectId?: number, confidential = false) =>
      (await b.invoke<Memo>('create_memo', { title, body: 'x', projectId, confidential })).id;
    const [journal, budget, shut, away] = [await make('Journal zinc', 2), await make('Plan zinc', 2), await make('Secret zinc', 2, true), await make('Ailleurs zinc')];
    const names = async (memoId?: number) =>
      Object.fromEntries((await b.invoke<LinkTarget[]>('find_link_targets', { query: 'zinc', kinds: ['note'], memoId })).map((x) => [x.target, x.wikilink]));
    expect(await names(journal)).toEqual({ [journal]: 'Journal zinc', [budget]: 'Plan zinc', [shut]: null, [away]: null });
    for (const from of [away, shut, undefined]) expect(Object.values(await names(from))).toEqual([null, null, null, null]);
  });

  it('matches as the core does: one typo in a word of 4 characters or more, hyphenated words kept whole', async () => {
    const b = fresh();
    const titles = async (query: string) =>
      (await b.invoke<LinkTarget[]>('find_link_targets', { query, kinds: ['meeting', 'note'], limit: 50 })).map((t) => t.title);
    // Two letters swapped: the same targets, in the same order.
    await b.invoke<Memo>('create_memo', { title: 'Daily des jardiniers', body: 'Texte.' });
    const exact = await titles('daily');
    expect(exact).toEqual(expect.arrayContaining(['Daily CYGNE', 'Daily des jardiniers']));
    expect(await titles('dialy')).toEqual(exact);
    // A typo in a word shorter than 4 characters is not tolerated, nor two typos.
    expect(await titles('daily cgy')).toEqual([]);
    expect(await titles('dialy cgyne')).toEqual([]);
    // « ms-booking » is one word: « ms-book » starts it, « booking » does not.
    await b.invoke<Memo>('create_memo', { title: 'Bilan ms-booking', body: 'Texte.' });
    expect(await titles('ms-book')).toContain('Bilan ms-booking');
    expect(await titles('booking')).not.toContain('Bilan ms-booking');
  });

  it('puts exact matches before matches with a typo', async () => {
    const b = fresh();
    await b.invoke<Memo>('create_memo', { title: 'Canaris du port', body: 'Texte.' });
    await b.invoke<Memo>('create_memo', { title: 'Canards du port', body: 'Texte.' });
    const found = await b.invoke<LinkTarget[]>('find_link_targets', { query: 'canard', kinds: ['note'] });
    // « Canards » starts with « canard »; « Canaris » is one substitution away, and older.
    expect(found.map((t) => t.title)).toEqual(['Canards du port', 'Canaris du port']);
  });

  it('puts the asked project first and honours the limit', async () => {
    const b = fresh();
    const all = await b.invoke<LinkTarget[]>('find_link_targets', { query: '', limit: 50 });
    expect(new Set(all.map((t) => t.kind)).size).toBeGreaterThan(3);
    const one = await b.invoke<LinkTarget[]>('find_link_targets', { query: '', projectId: 2, limit: 1 });
    expect(one).toHaveLength(1);
    expect(one[0].project_id === 2 || (one[0].kind === 'project' && one[0].target === '2')).toBe(true);
    // The core's own message (`checked_line`).
    expect(await refuses(b.invoke('find_link_targets', { query: 'x'.repeat(201) }))).toBe('query trop long (plus de 200 caractères)');
  });
});

describe('mock resolve_links', () => {
  it('resolves a missing meeting as deleted and a missing action of an existing meeting as not_in_report', async () => {
    const b = fresh();
    const [daily] = (await b.invoke<MeetingSummary[]>('list_meetings')).filter((m) => m.title === 'Daily CYGNE');
    const out = await b.invoke<ResolvedLink[]>('resolve_links', {
      links: [
        { kind: 'meeting', target: daily.id },
        { kind: 'meeting', target: '20200101-0000-absent' },
        { kind: 'action', target: `${daily.id}/9999` },
        { kind: 'note', target: '1' },
        { kind: 'note', target: 'not-an-id' },
      ],
    });
    expect(out.map((r) => r.status)).toEqual(['found', 'deleted', 'not_in_report', 'found', 'deleted']);
    expect(out[0]).toMatchObject({ title: 'Daily CYGNE', meeting_id: daily.id });
    expect(out[1]).toMatchObject({ title: null, meeting_id: null });
    expect(out[2].meeting_id).toBe(daily.id);
    expect(out[3].title).toBe('Pistes pour la réservation de salles');
  });

  it('refuses more than 500 references', async () => {
    const links = Array.from({ length: 501 }, (_, i) => ({ kind: 'note', target: String(i + 1) }));
    expect(await refuses(fresh().invoke('resolve_links', { links }))).toContain('trop de références à la fois (500 au plus)');
  });
});

describe('mock confidentiality of references', () => {
  it('makes a note citing a confidential mock meeting confidential, and refuses making it public', async () => {
    const b = fresh();
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    const body = cite('Daily CYGNE', 'meeting', 'daily-cygne');
    const m = await b.invoke<Memo>('create_memo', { title: 'Suite', body });
    expect(m.confidential).toBe(true);
    expect(await refuses(b.invoke('update_memo', { id: m.id, confidential: false }))).toBe(
      'cette note cite du contenu confidentiel : « Daily CYGNE »',
    );
    // Removing the reference and going public in one update works.
    const freed = await b.invoke<Memo>('update_memo', { id: m.id, body: 'Rien à citer.', confidential: false });
    expect(freed.confidential).toBe(false);
    // A public note that starts citing becomes confidential at save; a note citing itself never blocks.
    const plain = await b.invoke<Memo>('create_memo', { title: 'Autre', body: 'Texte.' });
    expect((await b.invoke<Memo>('update_memo', { id: plain.id, body })).confidential).toBe(true);
    const own = await b.invoke<Memo>('create_memo', { title: 'Soi', body: 'Texte.' });
    const selfBody = cite('Soi', 'note', String(own.id));
    expect((await b.invoke<Memo>('update_memo', { id: own.id, body: selfBody, confidential: false })).confidential).toBe(false);
  });

  it('names the labels as the core does: no repeats, cut to 80 characters, at most 5, an empty one by its title', async () => {
    const b = fresh();
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    const long = 'é'.repeat(100);
    const labels = [long, 'B', 'B', 'C', 'D', 'E', 'F'];
    const body = labels.map((l) => cite(l, 'meeting', 'daily-cygne')).join(' ');
    const m = await b.invoke<Memo>('create_memo', { title: 'Suite', body });
    const cut = `${'é'.repeat(79)}…`;
    expect(await refuses(b.invoke('update_memo', { id: m.id, confidential: false }))).toBe(
      `cette note cite du contenu confidentiel : « ${cut} », « B », « C », « D », « E », …`,
    );
    // An empty label is named by the target's title, never by its address.
    await b.invoke('update_memo', { id: m.id, body: cite(' ', 'meeting', 'daily-cygne') });
    expect(await refuses(b.invoke('update_memo', { id: m.id, confidential: false }))).toBe(
      'cette note cite du contenu confidentiel : « Daily CYGNE »',
    );
  });
});

describe('mock exports of a note that cites actions (#1097)', () => {
  it('writes the live status in the boxes of the items that start with an action', async () => {
    const b = fresh();
    const [a, c] = await b.invoke<{ id: number; meeting_id: string; status: string }[]>('list_actions', { filter: { status: 'open' } });
    const ref = (x: typeof a) => `[x](steno:action/${x.meeting_id}/${x.id})`;
    const body = `- [ ] ${ref(a)}\n- [x] ${ref(c)}\n- [ ] relire avant ${ref(a)}`;
    const memo = await b.invoke<Memo>('create_memo', { body });
    await b.invoke('set_action_status', { id: a.id, status: 'done' });
    const exported = await b.invoke<string>('export_memo', { id: memo.id });
    expect(exported).toMatch(/^- \[x\] .*\n- \[ \] .*\n- \[ \] relire avant /m);
    expect((await b.invoke<Memo>('get_memo', { id: memo.id })).body).toBe(body);
  });
});
