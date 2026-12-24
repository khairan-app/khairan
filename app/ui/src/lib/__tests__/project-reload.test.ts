import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingSummary, MemoPage, MemoSummary, MemosChanged, ProjectDetail } from '../types';
import { router } from '../router.svelte';
import { toasts } from '../ui.svelte';
import ProjectPage from '../../routes/ProjectDetail.svelte';

// The project page reloads only for events that concern it, and then only what meetings and
// reports change; it coalesces bursts of events into one reload, and keeps the page it shows when a
// background reload fails (issue #467).

const mocks = vi.hoisted(() => ({
  calls: [] as string[],
  getProject: vi.fn(),
  listMeetings: vi.fn(),
  listReportTemplates: vi.fn(),
  listActions: vi.fn(),
  listMemoSummaries: vi.fn(),
  // « Cité dans » under the notes: no note cites the project.
  listBacklinks: vi.fn(async () => ({ backlinks: [], next: null, total: 0 })),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));
vi.mock('../api', () => ({
  isTauri: true,
  openExternal: () => {},
  // Counts every call; every other call answers an empty list (or nothing for the settings).
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        (...args: unknown[]) => {
          mocks.calls.push(k);
          if (k in mocks) return (mocks[k as keyof typeof mocks] as (...a: unknown[]) => unknown)(...args);
          return Promise.resolve(k === 'getSettings' ? {} : k === 'projectBrief' || k === 'liveState' ? null : []);
        },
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

const project = {
  id: 7, name: 'Synthetic Nova', context: '', template: null, archived: false, created_at: '2026-11-01T09:00:00Z', updated_at: null,
  files: [], doc_chars: 0, doc_limit: 100_000, status: null, status_job: null, check_job: null,
} as unknown as ProjectDetail;
const ours = { id: 'synthetic-ours', title: 'Revue Nova', status: 'done', started_at: '2026-11-24T10:00:00+01:00', project_id: 7 } as unknown as MeetingSummary;

const memo = (id: number, title: string, projectId: number | null, at: string): MemoSummary => ({
  id, title, first_line: '', excerpt: '', project_id: projectId, confidential: false, source: 'typed', tags: [], created_at: at, updated_at: at, revision: 1,
});
/** The project's notes as the core lists them; `next` set when an older page follows. */
let notes: MemoSummary[] = [];
let notesNext: MemoPage['next'] = null;
let notesTotal = 0;
const notesPage = (): MemoPage => ({ memos: structuredClone(notes), next: notesNext, total: notesTotal });

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;

async function settle(ms = 0) {
  await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

/** Longer than the reload delay: a coalesced reload has run once this resolves. */
const afterReloadDelay = () => settle(400);

function open(tab: string) {
  router.route = { path: '/projects/7', parts: ['projects', '7'], query: { tab } };
  components.push(mount(ProjectPage, { target, props: { id: 7 } }));
  flushSync();
}

function emit(name: string, payload: unknown) {
  for (const f of mocks.handlers.get(name) ?? []) f(payload);
}

beforeEach(() => {
  notes = [memo(1, 'Pistes export', 7, '2026-11-24T10:00:00Z')];
  notesNext = null;
  notesTotal = 1;
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers.clear();
  mocks.calls.length = 0;
  for (const m of [mocks.getProject, mocks.listMeetings, mocks.listReportTemplates, mocks.listActions, mocks.listMemoSummaries]) m.mockReset();
  mocks.getProject.mockImplementation(async () => structuredClone(project));
  mocks.listMeetings.mockImplementation(async (q: { projectId?: number }) => (q.projectId === 7 ? [structuredClone(ours)] : []));
  mocks.listReportTemplates.mockResolvedValue([]);
  mocks.listActions.mockResolvedValue([]);
  mocks.listMemoSummaries.mockImplementation(async () => notesPage());
  toasts.list = [];
});

afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
});

describe('project page reloads', () => {
  it('makes no call for the reports of another project’s meetings', async () => {
    open('meetings');
    await settle();
    expect(target.querySelector('h1')?.textContent).toBe('Synthetic Nova');
    mocks.calls.length = 0;

    for (let v = 1; v <= 3; v++) emit('steno://report', { meeting_id: 'synthetic-elsewhere', version: v });
    await afterReloadDelay();
    expect(mocks.calls).toEqual([]);
  });

  it('reloads once for a burst of events about the project', async () => {
    open('meetings');
    await settle();
    mocks.calls.length = 0;

    emit('steno://report', { meeting_id: ours.id, version: 2 });
    emit('steno://meetings', null);
    emit('steno://meetings', null);
    emit('steno://report', { meeting_id: ours.id, version: 3 });
    await afterReloadDelay();
    expect(mocks.calls.filter((k) => k === 'getProject')).toHaveLength(1);
  });

  it('does not read settings, templates, repositories or connectors again on an event', async () => {
    open('reports');
    await settle();
    mocks.calls.length = 0;

    emit('steno://meetings', null);
    emit('steno://report', { meeting_id: ours.id, version: 2 });
    await afterReloadDelay();
    expect(mocks.calls).toContain('getProject');
    expect(mocks.calls).toContain('listProjectReports');
    for (const k of ['getSettings', 'listReportTemplates', 'listRepos', 'listConnectors']) expect(mocks.calls).not.toContain(k);
  });

  it('reads them again when the Settings tab opens, without reloading the project', async () => {
    open('meetings');
    await settle();
    expect(mocks.calls).toContain('getSettings');
    mocks.calls.length = 0;

    router.route = { ...router.route, query: { tab: 'settings' } };
    await settle();
    for (const k of ['getSettings', 'listReportTemplates', 'listRepos', 'listConnectors']) expect(mocks.calls).toContain(k);
    expect(mocks.calls).not.toContain('getProject');
    expect(mocks.calls).not.toContain('listProjectReports');
  });

  it('keeps the page and shows a toast when the settings cannot be read', async () => {
    mocks.listReportTemplates.mockRejectedValueOnce(new Error('Les modèles sont illisibles.'));
    open('meetings');
    await settle();
    expect(target.querySelector('h1')?.textContent).toBe('Synthetic Nova');
    expect(toasts.list.map((x) => x.text)).toContain('Les modèles sont illisibles.');
  });

  it('keeps the page and shows a toast when a background reload fails', async () => {
    open('meetings');
    await settle();
    expect(target.querySelector('h1')?.textContent).toBe('Synthetic Nova');

    mocks.listActions.mockRejectedValueOnce(new Error('Le cœur ne répond pas.'));
    emit('steno://meetings', null);
    await afterReloadDelay();
    expect(target.querySelector('h1')?.textContent).toBe('Synthetic Nova');
    expect(target.querySelector('h2')?.textContent).not.toBe('Le cœur ne répond pas.');
    expect(toasts.list.map((x) => x.text)).toContain('Le cœur ne répond pas.');
  });

  it('still shows the error page when the first load fails', async () => {
    mocks.getProject.mockRejectedValueOnce(new Error('projet introuvable'));
    open('meetings');
    await settle();
    expect(target.querySelector('h2')?.textContent).toBe('projet introuvable');
    expect(target.querySelector('h1')).toBeNull();
  });

  it('a memos event patches this project\'s notes and ignores another project\'s', async () => {
    open('notes');
    await settle();
    const rows = () => [...target.querySelectorAll('a.nrow')].map((a) => a.getAttribute('href'));
    const tabCount = () => target.querySelector('#psec-notes .cnt')?.textContent;
    expect(rows()).toEqual(['#/notes/1']);
    expect(tabCount()).toBe('1');
    mocks.calls.length = 0;

    // A note moved into the project.
    emit('steno://memos', { id: 5, change: 'meta', memo: memo(5, 'Idée déplacée', 7, '2026-11-25T09:00:00Z'), write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    expect(rows()).toEqual(['#/notes/5', '#/notes/1']);
    expect(tabCount()).toBe('2');
    expect(mocks.calls).toEqual([]);

    // Another project's note: nothing changes, nothing is called.
    emit('steno://memos', { id: 6, change: 'body', memo: memo(6, 'Ailleurs', 4, '2026-11-25T10:00:00Z'), write_id: null, links_changed: false } satisfies MemosChanged);
    emit('steno://memos', { id: 6, change: 'meta', memo: memo(6, 'Ailleurs', 4, '2026-11-25T10:01:00Z'), write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    expect(rows()).toEqual(['#/notes/5', '#/notes/1']);
    expect(mocks.calls).toEqual([]);

    // Moved out again: it leaves, and the count goes back.
    emit('steno://memos', { id: 5, change: 'meta', memo: memo(5, 'Idée déplacée', 4, '2026-11-25T11:00:00Z'), write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    expect(rows()).toEqual(['#/notes/1']);
    expect(tabCount()).toBe('1');
    expect(mocks.calls).toEqual([]);

    // Several notes changed at once: the notes only, never the project.
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    expect(mocks.calls.filter((k) => k === 'listMemoSummaries')).toHaveLength(1);
    expect(mocks.calls).not.toContain('getProject');
  });

  it('a note not loaded (older pages unread) leaving the project counts again, without reloading the list', async () => {
    notes = [memo(9, 'Récente', 7, '2026-11-26T10:00:00Z')];
    notesNext = { updated_at: '2026-11-26T10:00:00Z', id: 9 };
    notesTotal = 150;
    open('notes');
    await settle();
    mocks.calls.length = 0;
    mocks.listMemoSummaries.mockClear();

    notesTotal = 149;
    emit('steno://memos', { id: 2, change: 'deleted', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    // One call for the count only: one row asked, the list kept.
    expect(mocks.listMemoSummaries).toHaveBeenCalledTimes(1);
    expect(mocks.listMemoSummaries).toHaveBeenCalledWith({ projectId: 7, limit: 1 });
    expect([...target.querySelectorAll('a.nrow')].map((a) => a.getAttribute('href'))).toEqual(['#/notes/9']);
    expect(mocks.calls).not.toContain('getProject');
  });

  it('a page emptied by patches reads the notes again instead of saying the project has none', async () => {
    notes = [memo(9, 'Récente', 7, '2026-11-26T10:00:00Z')];
    notesNext = { updated_at: '2026-11-26T10:00:00Z', id: 9 };
    notesTotal = 2;
    open('notes');
    await settle();
    const rows = () => [...target.querySelectorAll('a.nrow')].map((a) => a.getAttribute('href'));
    expect(rows()).toEqual(['#/notes/9']);

    // The only note loaded leaves the project; an older one, never loaded, is still in it.
    notes = [memo(8, 'Plus ancienne', 7, '2026-11-20T10:00:00Z')];
    notesNext = null;
    notesTotal = 1;
    emit('steno://memos', { id: 9, change: 'meta', memo: memo(9, 'Récente', 4, '2026-11-26T11:00:00Z'), write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    expect(rows()).toEqual(['#/notes/8']);
    expect(target.querySelector('#psec-notes .cnt')?.textContent).toBe('1');
  });

  it('a failed older-notes read is not reported once a reload has replaced the list', async () => {
    notes = [memo(9, 'Récente', 7, '2026-11-26T10:00:00Z')];
    notesNext = { updated_at: '2026-11-26T10:00:00Z', id: 9 };
    notesTotal = 2;
    let fail: (e: Error) => void = () => {};
    mocks.listMemoSummaries.mockImplementation(async (f: { after?: unknown }) => (f.after ? new Promise((_, reject) => (fail = reject)) : notesPage()));
    open('notes');
    await settle();
    [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.includes('Afficher les notes plus anciennes'))!.click();
    await settle();
    emit('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    await afterReloadDelay();
    fail(new Error('Le cœur ne répond pas.'));
    await settle();
    expect(toasts.list.map((x) => x.text)).not.toContain('Le cœur ne répond pas.');
  });
});
