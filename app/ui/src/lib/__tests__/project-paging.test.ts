import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingFilter, MeetingSummary, MemoFilter, MemoPage, MemoSummary, ProjectDetail } from '../types';
import { parseHash, router } from '../router.svelte';
import { setLang } from '../i18n.svelte';
import ProjectDetailScreen from '../../routes/ProjectDetail.svelte';

// The project page loads its meetings 100 at a time, with a button for older ones instead of
// silently stopping at the 500 most recent (#449). The picker of meetings to attach reads all those
// without a project, and searches them (#1293).

/** Made-up meetings: 250 in project 1, 150 without a project, one every six hours, newest first. */
const meeting = (i: number, projectId: number | null): MeetingSummary =>
  ({
    id: `${projectId ? 'p' : 'free'}-${i + 1}`, title: `${projectId ? 'Project' : 'Loose'} meeting ${i + 1}`,
    started_at: new Date(Date.UTC(2026, 10, 30) - i * 6 * 3_600_000).toISOString(), ended_at: null,
    status: 'done', confidential: false, project_id: projectId, open_actions: 0,
  }) as unknown as MeetingSummary;
const inProject = Array.from({ length: 250 }, (_, i) => meeting(i, 1));
let loose: MeetingSummary[] = [];

function listMeetings(f: MeetingFilter): Promise<MeetingSummary[]> {
  const all = f.projectId ? inProject : f.noProject ? loose : [];
  const from = f.offset ?? 0;
  return Promise.resolve(all.slice(from, from + (f.limit ?? 50)));
}

/** Made-up notes: 150 in project 1, one an hour, most recently changed first. */
const note = (i: number): MemoSummary => {
  const at = new Date(Date.UTC(2026, 10, 30) - i * 3_600_000).toISOString();
  return { id: 1000 - i, title: `Project note ${i + 1}`, first_line: '', excerpt: '', project_id: 1, confidential: false, source: 'typed', tags: [], created_at: at, updated_at: at, revision: 1 };
};
const projectNotes = Array.from({ length: 150 }, (_, i) => note(i));

/** Keyset paging as the core does it: after `(updated_at, id)`, both descending. */
function listMemoSummaries(f: MemoFilter = {}): Promise<MemoPage> {
  const all = f.projectId === 1 ? projectNotes : [];
  const after = f.after;
  const rest = after ? all.filter((m) => m.updated_at < after.updated_at || (m.updated_at === after.updated_at && m.id < after.id)) : all;
  const memos = rest.slice(0, f.limit ?? 50);
  const last = memos.at(-1);
  const next = rest.length > memos.length && last ? { updated_at: last.updated_at, id: last.id } : null;
  return Promise.resolve({ memos, next, total: all.length });
}

const mocks = vi.hoisted(() => ({ getProject: vi.fn(), getSettings: vi.fn(), listMeetings: vi.fn(), listMemoSummaries: vi.fn() }));
const events = vi.hoisted(() => new Map<string, () => void>());
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing (lists are empty).
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(list|detect)/.test(k) ? [] : null)) }),
  onEvent: (name: string, cb: () => void) => {
    events.set(name, cb);
    return () => events.delete(name);
  },
  onResync: () => () => {},
  openExternal: () => {},
}));

const project = {
  id: 1, name: 'Atelier Pivoine', context: '', template: null, archived: false,
  created_at: '2026-01-05T09:00:00Z', updated_at: null, retention_days: null, files: [], series: [],
} as unknown as ProjectDetail;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
const titles = () => [...target.querySelectorAll('.mrow .mlink .title')].map((e) => e.textContent?.trim());
const choices = () => [...target.querySelectorAll('dialog .choices label')];
const button = (label: string) => [...target.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === label);

async function open() {
  app = mount(ProjectDetailScreen, { target, props: { id: 1 } });
  await settle();
}

beforeEach(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true;
  };
  setLang('en');
  router.route = parseHash('#/projects/1?tab=meetings');
  loose = Array.from({ length: 150 }, (_, i) => meeting(i, null));
  mocks.getProject.mockResolvedValue(project);
  mocks.getSettings.mockResolvedValue({ privacy: {}, report: {}, agent: {} });
  mocks.listMeetings.mockImplementation(listMeetings);
  mocks.listMemoSummaries.mockImplementation(listMemoSummaries);
  events.clear();
  target = document.createElement('div');
  document.body.appendChild(target);
});
afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
  vi.clearAllMocks();
  setLang('fr');
});

describe('ProjectDetail: meeting paging', () => {
  it('loads the project meetings 100 at a time and reaches the oldest one', async () => {
    await open();
    expect(titles()).toHaveLength(100);
    expect(mocks.listMeetings).toHaveBeenCalledWith({ projectId: 1, limit: 100 });

    button('Show older meetings')!.click();
    await settle();
    expect(titles()).toHaveLength(200);
    expect(mocks.listMeetings).toHaveBeenLastCalledWith({ projectId: 1, limit: 100, offset: 100 });

    button('Show older meetings')!.click();
    await settle();
    expect(titles()).toHaveLength(250);
    expect(titles().at(-1)).toBe('Project meeting 250');
    expect(new Set(titles()).size).toBe(250);
    // The last page was not full: there is nothing older.
    expect(button('Show older meetings')).toBeUndefined();
  });

  it('keeps as many meetings as were shown when the meetings change', async () => {
    await open();
    button('Show older meetings')!.click();
    await settle();
    expect(titles()).toHaveLength(200);

    events.get('steno://meetings')!();
    await new Promise((r) => setTimeout(r, 350));
    await settle();
    expect(titles()).toHaveLength(200);
    expect(mocks.listMeetings).toHaveBeenCalledWith({ projectId: 1, limit: 200 });
    expect(button('Show older meetings')).toBeDefined();
  });

  it('offers every meeting without a project to attach, hundreds of them, and searches them', async () => {
    loose = Array.from({ length: 800 }, (_, i) => meeting(i, null));
    await open();
    // Not read with the page: only to know whether there is one.
    expect(mocks.listMeetings).toHaveBeenCalledWith({ noProject: true, limit: 2 });
    button('Add meetings…')!.click();
    await settle();
    expect(choices()).toHaveLength(800);

    const search = target.querySelector<HTMLInputElement>('dialog input[type="search"]')!;
    search.value = 'loose meeting 800';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    expect(choices()).toHaveLength(1);
  });

  it('shows no button for older meetings when every meeting fits in one page', async () => {
    mocks.listMeetings.mockImplementation((f: MeetingFilter) => (f.projectId ? Promise.resolve(inProject.slice(0, 7)) : listMeetings(f)));
    await open();
    expect(titles()).toHaveLength(7);
    expect(button('Show older meetings')).toBeUndefined();
  });
});

describe('ProjectDetail: note paging', () => {
  const notes = () => [...target.querySelectorAll('a.nrow .title')].map((e) => e.textContent?.trim());

  it('Show older notes loads the next page', async () => {
    router.route = parseHash('#/projects/1?tab=notes');
    await open();
    expect(notes()).toHaveLength(100);
    expect(mocks.listMemoSummaries).toHaveBeenCalledWith({ projectId: 1, limit: 100, pinsFirst: true });
    expect(target.querySelector('#ptab-notes .cnt')?.textContent).toBe('150');

    button('Show older notes')!.click();
    await settle();
    // After the last row shown, not the core's cursor: a patched list never skips a note.
    const last = projectNotes[99];
    expect(mocks.listMemoSummaries).toHaveBeenLastCalledWith({ projectId: 1, limit: 100, pinsFirst: true, after: { updated_at: last.updated_at, id: last.id } });
    expect(notes()).toHaveLength(150);
    expect(new Set(notes()).size).toBe(150);
    expect(notes().at(-1)).toBe('Project note 150');
    expect(button('Show older notes')).toBeUndefined();
  });
});
