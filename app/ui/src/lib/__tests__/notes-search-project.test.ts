import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoPage, MemoSummary, ProjectDetail, SearchHit } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import Search from '../../routes/Search.svelte';
import ProjectPage from '../../routes/ProjectDetail.svelte';
import Notes from '../../routes/Notes.svelte';

// Notes in the Search page (one « Notes » group, links to the note) and in the project page
// (a Notes tab listing the project's notes only, patched or reloaded on `steno://memos`).

const mocks = vi.hoisted(() => ({
  search: vi.fn(),
  listMemos: vi.fn(),
  listMemoSummaries: vi.fn(),
  getProject: vi.fn(),
  createMemo: vi.fn(),
  confirm: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: true,
  openExternal: () => {},
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        k in mocks && k !== 'handlers' && k !== 'confirm' ? mocks[k as 'search'] : async () => (k === 'getSettings' ? {} : k === 'projectBrief' || k === 'liveState' || k === 'getDayNoteAround' ? null : []),
    },
  ),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
}));
vi.mock('../ui.svelte', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../ui.svelte')>()),
  confirmDialog: mocks.confirm,
}));

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;
async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
const memo = (id: number, title: string, extra: Partial<MemoSummary> = {}): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: 7, confidential: false, source: 'typed', tags: [],
  created_at: '2026-12-10T11:00:00+01:00', updated_at: '2026-12-10T11:20:00+01:00', revision: 1, ...extra,
});
/** A last page of `list_memo_summaries`; `total` counts every page. */
const page = (memos: MemoSummary[], total = memos.length): MemoPage => ({ memos, next: null, total });

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  for (const m of [mocks.search, mocks.listMemos, mocks.listMemoSummaries, mocks.getProject, mocks.createMemo]) m.mockReset();
  projects.list = [{ id: 7, name: 'Synthetic Nova', archived: false }] as never;
  projects.loaded = true;
});
afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
});

describe('Search page', () => {
  it('shows the note hits in one Notes group linking to the notes, apart from meeting groups', async () => {
    const hit = (extra: Partial<SearchHit>): SearchHit => ({ meeting_id: 'synthetic-a', title: 'Revue Nova', started_at: '2026-11-24T10:00:00+01:00', kind: 'segment', snippet: 'export', ts: null, segment_id: null, ...extra });
    mocks.search.mockResolvedValue([
      hit({}),
      hit({ meeting_id: '', memo_id: 4, kind: 'memo', title: 'Pistes export', snippet: 'export des salles' }),
      hit({ meeting_id: '', memo_id: 5, kind: 'memo', title: null, snippet: 'export du stock' }),
    ]);
    router.route = { path: '/search', parts: ['search'], query: { q: 'export' } };
    components.push(mount(Search, { target }));
    await settle(50);
    const links = [...target.querySelectorAll<HTMLAnchorElement>('a.hit')].map((a) => a.getAttribute('href'));
    expect(links).toEqual(['#/meetings/synthetic-a?tab=transcript', '#/notes/4?find=export', '#/notes/5?find=export']);
    expect(target.querySelectorAll('section.group')).toHaveLength(2);
    const titles = [...target.querySelectorAll('.gtitle')].map((e) => e.textContent ?? '');
    expect(titles.some((x) => x.includes('Notes'))).toBe(true);
    expect(target.querySelector('a[href="#/meetings/"]')).toBeNull();
  });

  it('names an untitled note hit as the Notes list does: first line of its excerpt, else its date', async () => {
    const memoHit = (memo_id: number, snippet: string): SearchHit => ({
      meeting_id: '', memo_id, kind: 'memo', title: null, snippet, started_at: '2026-12-10T11:20:00+01:00', ts: null, segment_id: null,
    });
    mocks.search.mockResolvedValue([
      memoHit(5, 'Export du stock\nle reste'),
      memoHit(6, '…du stock pour l’export'),
      memoHit(7, ''),
    ]);
    router.route = { path: '/search', parts: ['search'], query: { q: 'export' } };
    components.push(mount(Search, { target }));
    await settle(50);
    const labels = [...target.querySelectorAll('a.hit .mtitle')].map((e) => e.textContent);
    expect(labels).toEqual(['Export du stock', 'du stock pour l’export', '10 décembre 2026']);
    expect(target.textContent).not.toContain('Sans titre');
  });
});

describe('Project deletion dialog', () => {
  const project = { id: 7, name: 'Synthetic Nova', context: '', template: null, archived: false, created_at: '2026-11-01T09:00:00Z', updated_at: null, files: [], doc_chars: 0, doc_limit: 100_000, status: null, status_job: null, check_job: null } as unknown as ProjectDetail;
  async function deleteFromMenu(item: string) {
    router.route = { path: '/projects/7', parts: ['projects', '7'], query: { tab: 'notes' } };
    components.push(mount(ProjectPage, { target, props: { id: 7 } }));
    await settle();
    target.querySelector<HTMLButtonElement>('button[title="Actions du projet"]')!.click();
    await settle();
    [...target.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')].find((b) => b.textContent?.trim() === item)!.click();
    await settle();
  }
  beforeEach(() => {
    mocks.getProject.mockImplementation(async () => structuredClone(project));
    mocks.confirm.mockReset();
    mocks.confirm.mockResolvedValue(false);
  });

  it('says the project\'s notes stay, without a project, when it has some', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([memo(1, 'Pistes export'), memo(2, 'Point individuel')]));
    await deleteFromMenu('Supprimer le projet et ses réunions…');
    const asked = mocks.confirm.mock.calls[0][0] as { message: string };
    expect(asked.message).toContain('Sa réunion ira dans la corbeille pendant 30 jours');
    expect(asked.message).toContain('Ses 2 notes restent dans Khairan, sans projet.');
  });

  it('counts all the project\'s notes, not only the page loaded', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([memo(1, 'Pistes export'), memo(2, 'Point individuel')], 130));
    await deleteFromMenu('Supprimer le projet');
    const asked = mocks.confirm.mock.calls[0][0] as { message: string };
    expect(asked.message).toContain('Ses 130 notes restent dans Khairan, sans projet.');
    expect(target.querySelector('#psec-notes .cnt')?.textContent).toBe('130');
  });

  it('says nothing of notes when the project has none', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([]));
    await deleteFromMenu('Supprimer le projet');
    const asked = mocks.confirm.mock.calls[0][0] as { message: string };
    expect(asked.message).toBe('Le contexte et les documents du projet sont supprimés.');
  });
});

describe('Project Notes tab', () => {
  const project = { id: 7, name: 'Synthetic Nova', context: '', template: null, archived: false, created_at: '2026-11-01T09:00:00Z', updated_at: null, files: [], doc_chars: 0, doc_limit: 100_000, status: null, status_job: null, check_job: null } as unknown as ProjectDetail;
  function open() {
    router.route = { path: '/projects/7', parts: ['projects', '7'], query: { tab: 'notes' } };
    components.push(mount(ProjectPage, { target, props: { id: 7 } }));
  }
  beforeEach(() => {
    mocks.getProject.mockImplementation(async () => structuredClone(project));
  });

  it('asks for this project\'s notes and lists them, with the lock on a confidential one', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([memo(1, 'Pistes export'), memo(2, 'Point individuel', { confidential: true })]));
    open();
    await settle();
    expect(mocks.listMemoSummaries).toHaveBeenCalledWith({ projectId: 7, limit: 100, pinsFirst: true });
    expect(mocks.listMemos).not.toHaveBeenCalled();
    const rows = [...target.querySelectorAll<HTMLAnchorElement>('a.nrow')];
    expect(rows.map((a) => a.getAttribute('href'))).toEqual(['#/notes/1', '#/notes/2']);
    expect(rows[0].textContent).toContain('Pistes export');
    expect(rows[0].querySelector('[title="Confidentielle"]')).toBeNull();
    expect(rows[1].querySelector('[title="Confidentielle"]')).not.toBeNull();
  });

  it('says so when the project has no note, and offers « Nouvelle note » for this project', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([]));
    open();
    await settle();
    expect(target.textContent).toContain('Aucune note dans ce projet.');
    const a = [...target.querySelectorAll<HTMLAnchorElement>('a')].find((x) => x.textContent?.includes('Nouvelle note'));
    expect(a?.getAttribute('href')).toBe('#/notes/new?project=7');
    expect(mocks.createMemo).not.toHaveBeenCalled();
  });

  it('reloads once on a burst of steno://memos events', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page([]));
    open();
    await settle();
    mocks.listMemoSummaries.mockClear();
    mocks.listMemoSummaries.mockResolvedValue(page([memo(3, 'Nouvelle piste')]));
    // Several notes changed at once (`id: null`): the tab reads its notes again.
    for (let i = 0; i < 3; i++) for (const f of mocks.handlers.get('steno://memos') ?? []) f({ id: null, change: 'meta', memo: null });
    await settle(400);
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(1);
    expect(target.textContent).toContain('Nouvelle piste');
  });
});

describe('« Nouvelle note » from a project', () => {
  async function newNote(project: string) {
    mocks.listMemoSummaries.mockResolvedValue(page([]));
    mocks.createMemo.mockImplementation(async (i: { projectId?: number | null }) => ({ ...memo(9, 'Idée', { project_id: i.projectId ?? null }), body: '' }));
    projects.list = [
      { id: 7, name: 'Synthetic Nova', archived: false },
      { id: 8, name: 'Old Nova', archived: true },
    ] as never;
    router.route = { path: '/notes/new', parts: ['notes', 'new'], query: { project } };
    components.push(mount(Notes, { target }));
    await settle();
    const select = target.querySelector<HTMLSelectElement>('select[data-memo-project]')!;
    const value = select.value;
    const title = target.querySelector<HTMLTextAreaElement>('textarea[data-memo-title]')!;
    title.value = 'Idée';
    title.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    return value;
  }

  it('opens the editor with the project preselected and creates the note in it', async () => {
    expect(await newNote('7')).toBe('7');
    expect(mocks.createMemo).toHaveBeenCalledWith(expect.objectContaining({ title: 'Idée', projectId: 7 }));
  });
  it.each([['999'], ['8']])('ignores project %s (unknown or archived): no project, the note is still created', async (p) => {
    expect(await newNote(p)).toBe('');
    expect(mocks.createMemo).toHaveBeenCalledWith(expect.objectContaining({ title: 'Idée', projectId: null }));
  });
});
