// « Cité dans » (#1094): what reloads an open list, what is remembered, the snippet rule shared with
// the core, and the fake backend's `list_backlinks`, which mirrors the core's scopes.
import { afterEach, describe, expect, it } from 'vitest';
import type { Backlink, BacklinkPage, Memo, MemoSummary, MemosChanged, ResolvedLink } from '../types';
import { backlinkSnippet, backlinksCollapsed, backlinksEffect, patchBacklinks, setBacklinksCollapsed } from '../backlinks';
import { scanReferences } from '../references';
import { createMockBackend } from '../mock';

const entry = (memo_id: number, confidential = false): Backlink => ({
  memo_id, title: `Note ${memo_id}`, confidential, updated_at: '2026-12-01T10:00:00+01:00', snippet: confidential ? '' : 'Voir Plan',
});
const summary = (id: number, over: Partial<MemoSummary> = {}): MemoSummary => ({
  id, title: 'Suivi', first_line: 'Voir Plan', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-01T10:00:00+01:00', updated_at: '2026-12-02T10:00:00+01:00', revision: 2, ...over,
});
const event = (id: number | null, over: Partial<MemosChanged> = {}): MemosChanged => ({
  id, change: 'body', memo: id === null ? null : summary(id), write_id: null, links_changed: false, ...over,
});

describe('backlinksEffect', () => {
  const shown = [entry(4), entry(7, true)];

  it('never reloads for an autosave that keeps what a note cites', () => {
    expect(backlinksEffect(event(9), shown)).toBeNull();
    expect(backlinksEffect(event(4), shown)).toBe('patch');
    expect(backlinksEffect(event(4, { change: 'meta' }), shown)).toBe('patch');
  });

  it('reloads for a deletion, several notes at once, a change of what a note cites, a listed note’s confidentiality', () => {
    expect(backlinksEffect(event(9, { change: 'deleted', memo: null }), shown)).toBe('reload');
    expect(backlinksEffect(event(null, { change: 'meta' }), shown)).toBe('reload');
    expect(backlinksEffect(event(9, { links_changed: true }), shown)).toBe('reload');
    expect(backlinksEffect(event(4, { memo: summary(4, { confidential: true }) }), shown)).toBe('reload');
    expect(backlinksEffect(event(7, { memo: summary(7, { confidential: false }) }), shown)).toBe('reload');
  });

  it('patches the title and the date of a listed note', () => {
    const e = event(4, { change: 'meta', memo: summary(4, { title: 'Suivi Cygne', updated_at: '2026-12-03T09:00:00+01:00' }) });
    const out = patchBacklinks(shown, e, 'fr');
    expect(out[0]).toEqual({ ...shown[0], title: 'Suivi Cygne', updated_at: '2026-12-03T09:00:00+01:00' });
    expect(out[1]).toBe(shown[1]);
    // A note without title: its first line, as the lists name it.
    expect(patchBacklinks(shown, event(4, { memo: summary(4, { title: '' }) }), 'fr')[0].title).toBe('Voir Plan');
  });
});

describe('folded « Cité dans »', () => {
  afterEach(() => localStorage.clear());

  it('is open by default and remembered per kind', () => {
    expect(backlinksCollapsed('note')).toBe(false);
    setBacklinksCollapsed('note', true);
    expect(backlinksCollapsed('note')).toBe(true);
    expect(backlinksCollapsed('meeting')).toBe(false);
    setBacklinksCollapsed('note', false);
    expect(backlinksCollapsed('note')).toBe(false);
    localStorage.setItem('steno.backlinks.collapsed', '{not json');
    expect(backlinksCollapsed('note')).toBe(false);
  });
});

describe('backlinkSnippet', () => {
  const snippet = (body: string, target = 'steno:note/12') => backlinkSnippet(body, scanReferences(body).find((r) => body.slice(r.from, r.to).includes(`(${target})`))!);

  it('is the citing line as plain text, the reference read as its label (as the core)', () => {
    expect(snippet('# Suivi\n\nPremière ligne\n- Revoir **le** [Plan](steno:note/12) avec Inès\nFin')).toBe('Revoir le Plan avec Inès');
    expect(snippet('- [Prévenir](steno:action/m1/3)', 'steno:action/m1/3')).toBe('Prévenir');
  });

  it('cuts a long line around the reference, from a whole word', () => {
    const s = snippet(`${'mot '.repeat(400)} [Plan](steno:note/12) ${'suite '.repeat(400)}`);
    expect(s.startsWith('…mot ')).toBe(true);
    expect(s).toContain(' Plan suite');
    expect(s.endsWith('…')).toBe(true);
    expect([...s].length).toBeLessThanOrEqual(200);
  });
});

describe('mock list_backlinks', () => {
  const fresh = () => createMockBackend();
  const create = (b: ReturnType<typeof fresh>, title: string, body: string, more: Record<string, unknown> = {}) =>
    b.invoke<Memo>('create_memo', { title, body, ...more });
  const list = (b: ReturnType<typeof fresh>, kind: string, target: string, more: Record<string, unknown> = {}) =>
    b.invoke<BacklinkPage>('list_backlinks', { kind, target, ...more });

  it('lists the notes citing a note, never itself, most recent first, confidential ones by title only', async () => {
    const b = fresh();
    const plan = await create(b, 'Plan', 'Trois écrans');
    const a = await create(b, 'Suivi', `Voir [Plan](steno:note/${plan.id})`);
    const secret = await create(b, '', `Voir [Plan](steno:note/${plan.id})`, { confidential: true });
    await b.invoke('update_memo', { id: plan.id, body: `Moi : [Plan](steno:note/${plan.id})` });
    const page = await list(b, 'note', String(plan.id));
    expect(page.total).toBe(2);
    expect(page.backlinks.map((x) => [x.memo_id, x.title, x.snippet])).toEqual([
      [secret.id, 'Note confidentielle', ''],
      [a.id, 'Suivi', 'Voir Plan'],
    ]);
  });

  it('resolves wikilinks inside a linked folder only, and lists the notes naming a note', async () => {
    const b = fresh();
    const project = await b.invoke<{ id: number }>('create_project', { name: 'Hublot' });
    const p = { projectId: project.id };
    const budget = await create(b, 'Budget', 'x', p);
    const journal = await create(b, 'Journal', 'Relire [[budget|le budget]] et [[Inconnu]]', p);
    const outside = await create(b, 'Dehors', '[[Budget]]');
    const means = (from: Memo, ...names: string[]) =>
      b.invoke<(ResolvedLink | null)[]>('resolve_wikilinks', { memoId: from.id, names }).then((r) => r.map((x) => x?.target ?? null));
    expect(await means(journal, 'Budget')).toEqual([null]);
    await b.invoke('link_memo_folder', { dir: '/home/demo/Depots/Hublot', projectId: project.id });
    expect(await means(journal, 'Budget', 'Inconnu', 'BUDGET')).toEqual([String(budget.id), null, String(budget.id)]);
    expect(await means(outside, 'Budget')).toEqual([null]);
    const page = await list(b, 'note', String(budget.id));
    expect(page.backlinks.map((x) => [x.memo_id, x.snippet])).toEqual([[journal.id, 'Relire le budget et Inconnu']]);
    await b.invoke('update_memo', { id: budget.id, confidential: true });
    expect(await means(journal, 'Budget')).toEqual([null]);
  });

  it('gathers a meeting’s actions, decisions and extracts, and a person’s merged spellings', async () => {
    const b = fresh();
    const seeded = await list(b, 'meeting', 'daily-cygne');
    const before = seeded.total;
    expect(before).toBeGreaterThan(0);
    const action = await create(b, 'Action', '[Lot](steno:action/daily-cygne/1)');
    await create(b, 'Ailleurs', '[Lot](steno:action/daily-cygne-2/1)');
    const page = await list(b, 'meeting', 'daily-cygne');
    expect(page.total).toBe(before + 1);
    expect(page.backlinks[0].memo_id).toBe(action.id);

    const marie = await create(b, 'Marie', '[Marie](steno:person/marie)');
    const sophie = await create(b, 'Sophie', '[Sophie](steno:person/Sophie%20Bernard)');
    expect((await list(b, 'person', 'sophie bernard')).backlinks.map((x) => x.memo_id)).toEqual([sophie.id]);
    await b.invoke('merge_people', { key: 'sophie bernard', other: 'marie' });
    expect((await list(b, 'person', 'sophie bernard')).backlinks.map((x) => x.memo_id)).toEqual([sophie.id, marie.id]);
  });

  it('pages with its cursor and refuses an invalid target', async () => {
    const b = fresh();
    const plan = await create(b, 'Plan', 'x');
    for (let i = 0; i < 5; i++) await create(b, `N${i}`, `[Plan](steno:note/${plan.id})`);
    const first = await list(b, 'note', String(plan.id), { limit: 3 });
    expect(first.backlinks.length).toBe(3);
    const rest = await list(b, 'note', String(plan.id), { limit: 3, cursor: first.next });
    expect([...first.backlinks, ...rest.backlinks].map((x) => x.title)).toEqual(['N4', 'N3', 'N2', 'N1', 'N0']);
    expect(rest.next).toBeNull();
    await expect(list(b, 'note', 'abc')).rejects.toMatch(/Référence invalide/);
  });

  it('says when a write changed what a note cites', async () => {
    const b = fresh();
    const seen: boolean[] = [];
    await b.listen('steno://memos', (e) => seen.push((e as MemosChanged).links_changed));
    const m = await create(b, 'Suivi', 'Voir [Plan](steno:note/1)');
    await b.invoke('update_memo', { id: m.id, body: 'Revoir [Plan](steno:note/1) demain' });
    await b.invoke('update_memo', { id: m.id, body: 'Plus rien' });
    await b.invoke('set_memo_tags', { id: m.id, tags: ['Budget'] });
    expect(seen).toEqual([true, false, true, false]);
  });
});
