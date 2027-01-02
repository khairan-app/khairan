// What a meeting says of an open action (#1664): suggested with its sentence, never ticked alone.
import { flushSync, mount, tick, unmount, type Component } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Action, MeetingDetail, ProjectBrief as Brief, ProjectDetail } from '../types';
import { Corrections } from '../corrections.svelte';
import { projects } from '../projects.svelte';
import { toasts } from '../ui.svelte';
import ProjectBrief from '../components/ProjectBrief.svelte';
import Actions from '../../routes/Actions.svelte';
import ReportTab from '../../routes/meeting/ReportTab.svelte';
import ProjectActions from '../../routes/project/ProjectActions.svelte';

const mocks = vi.hoisted(() => ({
  listActions: vi.fn(), projectBrief: vi.fn(), setActionStatus: vi.fn(), leaveActionOpen: vi.fn(), keepAction: vi.fn(),
  updateAction: vi.fn(), removeAction: vi.fn(), restoreAction: vi.fn(), listDecisions: vi.fn(),
  getMeetingContext: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: vi.fn(),
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(get|list)/.test(k) ? [] : null)) }),
  onResync: () => () => {},
  onEvent: () => () => {},
}));

const QUOTE = 'Le devis est parti lundi.';
const base: Action = {
  id: 1, meeting_id: 'm-before', owner: 'Inès', text: 'Envoyer le devis', due: null, status: 'open',
  meeting_title: 'Point Atlas', meeting_started_at: '2026-11-10T09:00:00+01:00',
};
const said: Action = {
  ...base,
  said_done: {
    meeting_id: 'm-after', meeting_title: 'Revue Atlas', meeting_started_at: '2026-11-24T09:00:00+01:00', quote: QUOTE,
    source: { segment_ids: [7], t0: 52, t1: 55 },
  },
};
const old: Action = { ...base, id: 2, text: 'Relire la charte', ask_again: true };

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;
/** What the core has: the answers change it. */
let kept: Action[];

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
// eslint-disable-next-line @typescript-eslint/no-explicit-any
async function show(page: Component<any>, props: Record<string, unknown> = {}) {
  component = mount(page, { target, props });
  await settle();
}
const button = (name: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
async function press(name: string) {
  const b = button(name)!;
  b.focus();
  b.click();
  await settle();
}
const change = (id: number, by: Partial<Action>) => void (kept = kept.map((a) => (a.id === id ? { ...a, ...by } : a)));

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  kept = [said, old];
  for (const m of Object.values(mocks)) m.mockReset().mockResolvedValue(null);
  mocks.listActions.mockImplementation(async (f: { status?: string } = {}) => kept.filter((a) => !f.status || a.status === f.status));
  mocks.listDecisions.mockResolvedValue([]);
  mocks.projectBrief.mockImplementation(async (): Promise<Brief> => ({ last_meeting: null, actions: kept.filter((a) => a.status === 'open'), decisions: [], questions: '' }) as Brief);
  mocks.getMeetingContext.mockResolvedValue({ text: '', files: [], template: null });
  mocks.setActionStatus.mockImplementation(async (id: number, status: Action['status']) => change(id, { status, said_done: undefined }));
  mocks.leaveActionOpen.mockImplementation(async (id: number) => change(id, { said_done: undefined }));
  mocks.keepAction.mockImplementation(async (id: number) => change(id, { ask_again: undefined }));
  mocks.updateAction.mockImplementation(async (id: number, c: { due?: string }) => change(id, { due: c.due ?? null, ask_again: undefined }));
  mocks.removeAction.mockImplementation(async (id: number) => void (kept = kept.filter((a) => a.id !== id)));
  toasts.list = [];
  projects.list = [];
  projects.loaded = true;
});
afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

const project = () =>
  show(ProjectActions, {
    project: { id: 1 } as unknown as ProjectDetail, actions: kept, actionStatus: 'open', corrections: new Corrections(async () => {}),
    checking: false, checkActions: () => {}, reload: async () => {},
  });
const meeting = (actions_said_done: Action[], actions: Action[] = []) => ({
  meeting: { id: 'm-after', title: 'Revue Atlas', status: 'done', started_at: '2026-11-24T09:00:00+01:00', project_id: 1, confidential: false },
  speakers: [], notes: [], requests: [], refs: [], decisions: [], drafts: [], actions, actions_said_done,
  report: { meeting_id: 'm-after', markdown: '# Revue Atlas\n\n## En bref\n- Devis.', generated_at: '2026-11-24T09:30:00+01:00', provider: null, model: null, correlated: false, version: 1, edited: false },
  report_versions: [{ version: 1, generated_at: '2026-11-24T09:30:00+01:00', correlated: false, edited: false }],
}) as unknown as MeetingDetail;

it('shows the sentence, the meeting and the two answers in the four places', async () => {
  for (const place of [
    () => show(Actions),
    project,
    () => show(ProjectBrief, { projectId: 1 }),
    () => show(ReportTab, { detail: meeting([], [said]), reload: async () => {} }),
  ]) {
    await place();
    const group = target.querySelector('[role="group"][aria-label="Dite faite en réunion : Envoyer le devis"]')!;
    expect(group.textContent?.replace(/\s+/g, ' ')).toContain(`Dite faite le 24 novembre 2026 : « ${QUOTE} »`);
    expect(group.querySelector('a[href="#/meetings/m-after"]')?.textContent).toBe('Revue Atlas');
    expect(group.querySelector('a[href*="tab=transcript&segment=7"]')).not.toBeNull();
    expect(button('Cocher') && button('Laisser ouverte')).toBeTruthy();
    expect(mocks.setActionStatus).not.toHaveBeenCalled();
    await unmount(component!);
    component = null;
  }
});

it('shows both proofs together, with one pair of buttons', async () => {
  kept = [{ ...said, check: { status: 'done', evidence: 'MR fusionnée', url: null, checked_at: '2026-11-25T09:00:00Z' } }];
  await project();
  expect(target.querySelectorAll('[role="group"]')).toHaveLength(1);
  const text = target.querySelector('.said')!.textContent!;
  expect(text).toContain(QUOTE);
  expect(text).toContain('Semble faite');
  expect(text).toContain('MR fusionnée');
  expect(button('Marquer faite') ?? button('Écarter')).toBeUndefined();
});

it('ticks the action when asked, and only then', async () => {
  await show(ProjectBrief, { projectId: 1 });
  await press('Cocher');
  expect(mocks.setActionStatus.mock.calls).toEqual([[1, 'done']]);
  expect(target.textContent).not.toContain('Envoyer le devis');
  expect(toasts.list.map((m) => m.action?.label)).toEqual(['Annuler']);
});

it('leaves the action open, and the focus on it', async () => {
  await show(Actions);
  await press('Laisser ouverte');
  expect(mocks.leaveActionOpen.mock.calls).toEqual([[1]]);
  expect(mocks.setActionStatus).not.toHaveBeenCalled();
  expect(target.querySelector('.said')).toBeNull();
  expect(document.activeElement).toBe(target.querySelector('input[data-action="1"]'));
});

it('lists on the page of a meeting what it says of earlier actions', async () => {
  await show(ReportTab, { detail: meeting([said]), reload: async () => {} });
  expect(target.textContent).toContain('Actions dites faites pendant la réunion');
  expect(target.querySelector('.said')!.textContent).toContain(`Dite faite : « ${QUOTE} »`);
  expect(target.querySelector('a[href="#/meetings/m-before"]')?.textContent).toBe('Point Atlas');
  await press('Cocher');
  expect(mocks.setActionStatus.mock.calls).toEqual([[1, 'done']]);
});

it('asks apart about an old action, with its three answers', async () => {
  const asked = () => target.querySelector('section[aria-labelledby="asked-h"]');
  await show(Actions);
  expect([...asked()!.querySelectorAll('.txt')].map((e) => e.textContent)).toEqual(['Relire la charte']);
  await press('Garder');
  expect(mocks.keepAction.mock.calls).toEqual([[2]]);
  expect(asked()).toBeNull();
  expect(target.textContent).toContain('Relire la charte');

  change(2, { ask_again: true });
  await unmount(component!);
  await show(Actions);
  await press('Donner une date');
  const date = target.querySelector<HTMLInputElement>('.still input[type="date"]')!;
  expect(document.activeElement).toBe(date);
  date.value = '2027-02-01';
  date.dispatchEvent(new Event('input', { bubbles: true }));
  await settle();
  await press('Enregistrer');
  expect(mocks.updateAction.mock.calls).toEqual([[2, { due: '2027-02-01' }]]);

  change(2, { ask_again: true, due: null });
  await unmount(component!);
  await show(Actions);
  await press('Abandonner');
  expect(mocks.removeAction.mock.calls).toEqual([[2]]);
  expect(toasts.list.at(-1)?.action?.label).toBe('Annuler la suppression');
});
