import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, Decision, MeetingSummary, ProjectDetail, ProjectReport } from '../types';
import { parseHash, router } from '../router.svelte';
import { setLang } from '../i18n.svelte';
import ProjectDetailScreen from '../../routes/ProjectDetail.svelte';

// The project page opens on an overview and has five tabs (#1295). Every old `?tab=` route still
// opens the right tab, at the right section. Made-up data.

const mocks = vi.hoisted(() => ({
  getProject: vi.fn(), getSettings: vi.fn(), listMeetings: vi.fn(), listActions: vi.fn(), listDecisions: vi.fn(),
  listProjectReports: vi.fn(), detectAgents: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, {
    get: (_, k: string) =>
      k in mocks ? mocks[k as keyof typeof mocks]
        : k === 'listMemoSummaries' ? async () => ({ memos: [], pinned: [], next: null, total: 0 })
        : async () => (/^(list|detect)/.test(k) ? [] : null),
  }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: () => {},
}));

const project = {
  id: 1, name: 'Atelier Pivoine', context: '', template: null, archived: false,
  created_at: '2026-01-05T09:00:00Z', updated_at: null, retention_days: null, files: [], series: [], doc_chars: 0, doc_limit: 100_000,
} as unknown as ProjectDetail;
const meeting = (id: string, started_at: string, status = 'done') =>
  ({ id, title: `Point ${id}`, started_at, ended_at: null, status, confidential: false, project_id: 1, open_actions: 0 }) as unknown as MeetingSummary;
const report = (meeting_id: string, version: number): ProjectReport => ({
  meeting_id, title: `Point ${meeting_id}`, started_at: '2026-01-10T09:00:00Z', version,
  generated_at: '2026-01-10T11:00:00Z', markdown: `Compte rendu de ${meeting_id}`,
});
const action = (id: number, due: string | null) =>
  ({ id, meeting_id: 'a', owner: 'Léa', text: `Action ${id}`, due, status: 'open' }) as unknown as Action;
const decision = (id: number, replaced = false) =>
  ({ id, meeting_id: 'a', text: `Décision ${id}`, created_at: '2026-01-10T10:00:00Z', ...(replaced ? { replaced_in: 'b', replaced_by: 'Autre' } : {}) }) as unknown as Decision;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
async function open(tab: string | null) {
  router.route = parseHash(tab === null ? '#/projects/1' : `#/projects/1?tab=${tab}`);
  app = mount(ProjectDetailScreen, { target, props: { id: 1 } });
  await settle();
}
const tabs = () => [...target.querySelectorAll('[role="tab"]')];
const selected = () => tabs().find((b) => b.getAttribute('aria-selected') === 'true')?.id;
const headings = () => [...target.querySelectorAll('[role="tabpanel"] h2')].map((h) => h.textContent?.replace(/\s+/g, ' ').trim());

beforeEach(() => {
  setLang('fr');
  Element.prototype.scrollIntoView = vi.fn();
  mocks.getProject.mockResolvedValue(project);
  mocks.getSettings.mockResolvedValue({ privacy: {}, report: {}, agent: {} });
  mocks.listMeetings.mockImplementation(async (f: { projectId?: number }) =>
    f.projectId ? [meeting('b', '2026-01-12T09:00:00Z'), meeting('a', '2026-01-10T09:00:00Z')] : []);
  mocks.listActions.mockResolvedValue([action(1, '2099-01-01'), action(2, null), action(3, '2020-01-01'), action(4, null), action(5, null), action(6, null)]);
  mocks.listDecisions.mockResolvedValue([decision(1), decision(2, true), decision(3), decision(4), decision(5)]);
  mocks.listProjectReports.mockResolvedValue([report('b', 2), report('a', 1)]);
  mocks.detectAgents.mockResolvedValue([]);
  target = document.createElement('div');
  document.body.appendChild(target);
});
afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
  vi.clearAllMocks();
});

describe('ProjectDetail: tabs and overview (#1295)', () => {
  it('has five tabs and opens on the overview, also for an unknown one', async () => {
    await open(null);
    expect(tabs().map((b) => b.id)).toEqual(['ptab-overview', 'ptab-meetings', 'ptab-notes', 'ptab-actions', 'ptab-context']);
    expect(selected()).toBe('ptab-overview');
    unmount(app!);
    app = null;
    await open('constructor');
    expect(selected()).toBe('ptab-overview');
  });

  it.each([
    ['status', 'overview', null],
    ['meetings', 'meetings', null],
    ['reports', 'meetings', null],
    ['notes', 'notes', null],
    ['extracts', 'notes', 'psec-extracts'],
    ['actions', 'actions', null],
    ['decisions', 'actions', 'psec-decisions'],
    ['context', 'context', null],
    ['settings', 'context', 'psec-settings'],
  ])('the old ?tab=%s opens the %s tab at its section', async (old, tab, heading) => {
    await open(old);
    expect(selected()).toBe(`ptab-${tab}`);
    if (heading) {
      expect(document.activeElement?.id).toBe(heading);
      expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
    }
  });

  it('shows 5 open actions, late first, and 3 standing decisions, with links to all of them', async () => {
    await open(null);
    const rows = (id: string) => [...target.querySelectorAll(`section[aria-labelledby="${id}"] li`)].map((li) => li.textContent);
    expect(rows('pover-actions')).toHaveLength(5);
    expect(rows('pover-actions')[0]).toContain('Action 3');
    expect(rows('pover-decisions').join()).not.toContain('Décision 2');
    expect(rows('pover-decisions')).toHaveLength(3);
    expect(target.querySelector('a[href="#/projects/1?tab=actions"]')).not.toBeNull();
    expect(target.querySelector('a[href="#/projects/1?tab=decisions"]')).not.toBeNull();
  });

  it('shows the next planned meeting', async () => {
    mocks.listMeetings.mockImplementation(async (f: { projectId?: number }) =>
      f.projectId ? [meeting('z', '2099-02-01T09:00:00Z', 'planned'), meeting('y', '2099-01-01T09:00:00Z', 'planned'), meeting('old', '2020-01-01T09:00:00Z', 'planned')] : []);
    await open(null);
    expect(target.querySelector('a[href="#/meetings/y"]')).not.toBeNull();
    expect(target.querySelector('a[href="#/meetings/z"]')).toBeNull();
    expect(target.querySelector('a[href="#/meetings/old"]')).toBeNull();
  });

  it('gives each combined tab two headed sections with their counts', async () => {
    await open('actions');
    expect(headings()).toEqual(['Actions 6', 'Décisions 5']);
    unmount(app!);
    app = null;
    target.replaceChildren();
    await open('notes');
    expect(headings()).toEqual(['Notes', 'Extraits']);
    expect(target.querySelector('#ptab-notes .cnt')).toBeNull();
    expect(target.querySelector('#ptab-actions .cnt')).toBeNull();
  });

  it('puts the first steps on the overview, not on the meetings tab', async () => {
    mocks.listMeetings.mockResolvedValue([]);
    await open(null);
    expect(target.querySelectorAll('[data-project-start]')).toHaveLength(1);
    unmount(app!);
    app = null;
    target.replaceChildren();
    await open('meetings');
    expect(target.querySelector('[data-project-start]')).toBeNull();
    expect(target.textContent).toContain('Aucune réunion dans ce projet.');
  });

  it('asks for the agents only once the settings are shown', async () => {
    await open(null);
    expect(mocks.detectAgents).not.toHaveBeenCalled();
    router.route = parseHash('#/projects/1?tab=settings');
    await settle();
    expect(mocks.detectAgents).toHaveBeenCalledTimes(1);
  });

  it('unfolds one summary, or all of them, with their version', async () => {
    await open('meetings');
    expect(target.textContent).not.toContain('Compte rendu de b');
    target.querySelector<HTMLButtonElement>('button[aria-label="Compte rendu de « Point b »"]')!.click();
    await settle();
    expect(target.textContent).toContain('Compte rendu de b');
    expect(target.textContent).toContain('v2');
    expect(target.textContent).not.toContain('Compte rendu de a');
    unmount(app!);
    app = null;
    target.replaceChildren();
    await open('reports');
    expect(target.querySelector<HTMLInputElement>('input.switch')!.checked).toBe(true);
    expect(target.textContent).toContain('Compte rendu de a');
    expect(target.textContent).toContain('Compte rendu de b');
  });
});
