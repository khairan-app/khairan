// The message after a change of project offers « Régénérer » (#1294).
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentInfo, MeetingContext, MeetingDetail } from '../types';
import { router } from '../router.svelte';
import { loadProjects } from '../projects.svelte';
import { capabilities } from '../capabilities.svelte';
import { dismissToast, pauseToast, resumeToast, runToastAction, toasts } from '../ui.svelte';
import MeetingDetailView from '../../routes/MeetingDetail.svelte';

const mocks = vi.hoisted(() => ({
  getMeeting: vi.fn(),
  setMeetingProject: vi.fn(),
  getMeetingContext: vi.fn(),
  regenerateReport: vi.fn(),
  detectAgents: vi.fn(),
  confirm: vi.fn(),
  getSettings: async () => ({ agent: { provider: 'claude-code', tiers: { summary: { agent: '' } } } }),
  getProject: async () => ({ agent: null, confidential: false }),
  listProjects: async () => [{ id: 1, name: 'Nova' }, { id: 2, name: 'Brindille' }],
  getTranscript: async () => [],
  listReportTemplates: async () => [],
  getParticipants: async () => [],
  reloads: [] as (() => void)[],
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: vi.fn(),
  // Every other call answers nothing.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: (name: string, fn: () => void) => {
    if (name === 'steno://meetings') mocks.reloads.push(fn);
    return () => {};
  },
  onResync: () => () => {},
}));
vi.mock('../ui.svelte', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../ui.svelte')>()),
  confirmDialog: mocks.confirm,
}));

const ID = 'm-1294';
let projectId: number | null;
let edited: boolean;
let status: 'done' | 'live';
let hasReport: boolean;
const detail = (): MeetingDetail => ({
  meeting: {
    id: ID, title: 'Revue Nova', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
    ended_at: '2026-11-24T10:45:00+01:00', status, confidential: false, agent_provider: null,
    correlation: 'off', call_app: null, project_id: projectId,
  },
  speakers: [], notes: [], requests: [], refs: [], decisions: [], actions: [], drafts: [],
  report: hasReport ? { meeting_id: ID, markdown: '## En bref\n- Planning à revoir\n', generated_at: '2026-11-24T10:50:00+01:00', provider: null, model: null, correlated: false, edited, version: 1 } : null,
  report_versions: hasReport ? [{ version: 1, generated_at: '2026-11-24T10:50:00+01:00', correlated: false, edited }] : [],
});
const context = (extra: Partial<MeetingContext> = {}): MeetingContext =>
  ({ meeting_id: ID, text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null, ...extra });
const agent = (installed: boolean) => [{ id: 'claude-code', name: 'Claude Code', installed, error: null }] as unknown as AgentInfo[];

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

async function open() {
  // The list of projects the app has already read: the select offers them.
  await loadProjects();
  component = mount(MeetingDetailView, { target, props: { id: ID } });
  await settle();
}

async function changeProject(value: string) {
  const select = target.querySelector<HTMLSelectElement>('select.projsel')!;
  select.value = value;
  const before = toasts.list.at(-1)?.id;
  select.dispatchEvent(new Event('change', { bubbles: true }));
  await settle();
  // The message waits for the page to reload and for the agents to be read.
  if (status !== 'live') await vi.waitFor(() => expect(toasts.list.at(-1)?.id).not.toBe(before));
}

const message = () => toasts.list.filter((x) => x.text.startsWith('Projet changé.'));

describe('meeting page: « Régénérer » in the message about the project (#1294)', () => {
  beforeEach(() => {
    projectId = 1;
    edited = false;
    status = 'done';
    hasReport = true;
    mocks.getMeeting.mockImplementation(async () => detail());
    mocks.setMeetingProject.mockReset().mockImplementation(async (_: string, p: number | null) => {
      projectId = p;
      return null;
    });
    mocks.getMeetingContext.mockReset().mockResolvedValue(context());
    mocks.regenerateReport.mockReset().mockResolvedValue(null);
    mocks.detectAgents.mockReset().mockResolvedValue(agent(true));
    mocks.confirm.mockReset().mockResolvedValue(true);
    mocks.reloads.length = 0;
    capabilities.confidential_summary = false;
    router.route = { path: `/meetings/${ID}`, parts: ['meetings', ID], query: {} };
    target = document.createElement('div');
    document.body.appendChild(target);
  });
  afterEach(() => {
    if (component) unmount(component);
    component = null;
    target.remove();
    for (const x of [...toasts.list]) dismissToast(x.id);
    vi.useRealTimers();
  });

  it('regenerates this meeting’s summary', async () => {
    await open();
    await changeProject('2');
    expect(message().map((x) => x.action?.label)).toEqual(['Régénérer']);
    runToastAction(message()[0].id);
    await settle();
    expect(mocks.confirm).not.toHaveBeenCalled();
    expect(mocks.regenerateReport).toHaveBeenCalledExactlyOnceWith(ID);
  });

  it('asks first when the text was edited by hand, and does nothing if refused', async () => {
    edited = true;
    mocks.confirm.mockResolvedValue(false);
    await open();
    await changeProject('2');
    runToastAction(message()[0].id);
    await settle();
    expect(mocks.confirm).toHaveBeenCalledWith(expect.objectContaining({ title: 'Régénérer et remplacer vos modifications ?' }));
    expect(mocks.regenerateReport).not.toHaveBeenCalled();
  });

  it('stays long enough to reach the button', async () => {
    await open();
    await changeProject('2');
    const { id } = message()[0];
    // The delay starts again in full once a hold is released: counted here on a fake clock.
    vi.useFakeTimers();
    pauseToast(id, 'focus');
    vi.advanceTimersByTime(120_000);
    expect(message()).toHaveLength(1);
    resumeToast(id, 'focus');
    vi.advanceTimersByTime(20_000);
    expect(message()).toHaveLength(1);
  });

  it('keeps one message when the project is changed again', async () => {
    await open();
    await changeProject('2');
    await changeProject('1');
    expect(message()).toHaveLength(1);
  });

  const withoutButton: [string, () => void][] = [
    ['the agent of the summary is not installed', () => mocks.detectAgents.mockResolvedValue(agent(false))],
    ['a summary is already being written', () => mocks.getMeetingContext.mockResolvedValue(context({ in_progress: ['report'] }))],
  ];
  it.each(withoutButton)('has no button when %s', async (_, set) => {
    set();
    await open();
    await changeProject('2');
    expect(message()).toHaveLength(1);
    expect(message()[0].action).toBeUndefined();
  });

  it('has no button for a confidential meeting without a local model', async () => {
    mocks.getMeeting.mockImplementation(async () => {
      const d = detail();
      d.meeting.confidential = projectId === 2;
      return d;
    });
    await open();
    await changeProject('2');
    expect(message()[0].action).toBeUndefined();

    capabilities.confidential_summary = true;
    await changeProject('1');
    await changeProject('2');
    // The first message had no button and stays its time: the latest one has it.
    expect(message().at(-1)?.action?.label).toBe('Régénérer');
  });

  it('says nothing while listening', async () => {
    status = 'live';
    await open();
    await changeProject('2');
    expect(message()).toHaveLength(0);
  });

  it('does nothing when regeneration stopped being possible before the click', async () => {
    await open();
    await changeProject('2');
    status = 'live';
    // Listening resumed: the page reloads.
    for (const reload of mocks.reloads) reload();
    await settle();
    runToastAction(message()[0].id);
    await settle();
    expect(mocks.regenerateReport).not.toHaveBeenCalled();
  });

  it('goes away with the page, and its button then does nothing', async () => {
    await open();
    await changeProject('2');
    const action = message()[0].action!;
    // Another meeting is opened: `Meetings.svelte` recreates the page (`{#key}`).
    unmount(component!);
    component = null;
    await settle();
    expect(message()).toHaveLength(0);
    action.run();
    await settle();
    expect(mocks.regenerateReport).not.toHaveBeenCalled();
  });

  it('offers no button when the page was left before the message', async () => {
    let answer!: (a: AgentInfo[]) => void;
    mocks.detectAgents.mockReturnValue(new Promise((r) => (answer = r)));
    await open();
    const select = target.querySelector<HTMLSelectElement>('select.projsel')!;
    select.value = '2';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await vi.waitFor(() => expect(mocks.detectAgents).toHaveBeenCalled());
    unmount(component!);
    component = null;
    answer(agent(true));
    await settle();
    expect(message().map((x) => x.action)).toEqual([undefined]);
  });
});
