// A summary whose agent is not installed (#1310): the meeting page and the « Réunion terminée »
// window show a way forward instead of an action that cannot work.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingContext, MeetingDetail } from '../types';
import { capabilities } from '../capabilities.svelte';
import ReportTab from '../../routes/meeting/ReportTab.svelte';
import ContextDialog from '../components/ContextDialog.svelte';

const mocks = vi.hoisted(() => ({
  getMeetingContext: vi.fn(),
  getMeeting: vi.fn(),
  getSettings: vi.fn(),
  getProject: vi.fn(),
  detectAgents: vi.fn(),
  retryWithAgent: vi.fn(),
  regenerateReport: vi.fn(),
  reportNow: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  // Every other call answers an empty list.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
}));

const agent = (id: string, name: string, installed: boolean) => ({ id, name, installed, error: installed ? null : 'Introuvable', capabilities: {}, efforts: [] });
const AGENTS = [agent('claude-code', 'Claude Code', false), agent('codex', 'Codex', true), agent('opencode', 'OpenCode', false), agent('custom', 'Commande personnalisée', true), agent('local', 'IA locale', false)];
const settings = (provider = 'claude-code') => ({
  agent: { provider, tiers: { search: { agent: '' }, summary: { agent: '' }, quick: { agent: '' } } },
  report: { auto_summary: true, context_delay_s: 0, ask_context_on_stop: true },
});

function detail(extra: Partial<MeetingDetail['meeting']> = {}): MeetingDetail {
  return {
    meeting: {
      id: 'synthetic-nova', title: 'Revue Nova', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
      ended_at: '2026-11-24T10:45:00+01:00', status: 'error', confidential: false, agent_provider: null,
      correlation: 'on_demand', call_app: null, project_id: null, ...extra,
    },
    speakers: [], notes: [], requests: [], refs: [], decisions: [], actions: [], drafts: [], report: null, report_versions: [],
  };
}
const context = (extra: Partial<MeetingContext> = {}): MeetingContext =>
  ({ meeting_id: 'synthetic-nova', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null, ...extra });
const failed = context({ failure: { kind: 'report', error: 'un texte quelconque' } });

async function settle() {
  for (let i = 0; i < 10; i++) await tick();
  flushSync();
}
const buttons = () => [...document.querySelectorAll('button')].map((b) => (b.textContent ?? '').trim());
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => (b.textContent ?? '').trim() === name) as HTMLButtonElement | undefined;
const others = () => buttons().filter((b) => /^Utiliser |IA locale/.test(b));
const SETTINGS = 'Ouvrir Réglages → Agent IA';
const KEPT = 'La transcription est conservée';

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  location.hash = '#/meetings/synthetic-nova';
  Object.assign(capabilities, { confidential_summary: false, local_ready: false });
  Object.values(mocks).forEach((m) => m.mockReset().mockResolvedValue(null));
  mocks.getSettings.mockResolvedValue(settings());
  mocks.detectAgents.mockResolvedValue(AGENTS);
  mocks.getMeetingContext.mockResolvedValue(failed);
  mocks.getMeeting.mockResolvedValue(detail());
});
afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
});

async function showTab(d = detail()) {
  app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
  await settle();
}

describe('meeting page, summary failed because its agent is not installed', () => {
  it('offers the settings, the other installed agents and a local model, and sends nothing by itself', async () => {
    await showTab();
    expect(target.textContent).toContain(KEPT);
    expect(others()).toEqual(['Utiliser Codex pour ce compte rendu']);
    expect(target.textContent).toContain('Choisir un modèle d’IA locale');
    expect(button('Réessayer')!.classList.contains('primary')).toBe(false);
    expect(mocks.retryWithAgent).not.toHaveBeenCalled();
    button('Utiliser Codex pour ce compte rendu')!.click();
    await settle();
    expect(mocks.retryWithAgent.mock.calls).toEqual([['synthetic-nova', 'codex']]);
  });

  it('opens Settings → Agent IA', async () => {
    await showTab();
    button(SETTINGS)!.click();
    expect(location.hash).toBe('#/settings?section=agent');
  });

  it('writes with the local AI when its model is downloaded', async () => {
    capabilities.local_ready = true;
    await showTab();
    expect(target.textContent).not.toContain('Choisir un modèle d’IA locale');
    button('Rédiger avec l’IA locale')!.click();
    await settle();
    expect(mocks.retryWithAgent.mock.calls).toEqual([['synthetic-nova', 'local']]);
  });

  it('follows the project’s summary agent', async () => {
    mocks.getSettings.mockResolvedValue(settings('codex'));
    mocks.getProject.mockResolvedValue({ confidential: false, agent: { summary: { agent: 'opencode' } } });
    await showTab(detail({ project_id: 4 }));
    expect(mocks.getProject).toHaveBeenCalledWith(4);
    expect(others()).toEqual(['Utiliser Codex pour ce compte rendu']);
  });

  it('says it under a report whose regeneration failed too', async () => {
    const d = detail({ status: 'done' });
    d.report = { meeting_id: 'synthetic-nova', markdown: '# Revue Nova\n', generated_at: '2026-11-24T10:50:00+01:00', provider: null, model: null, correlated: false, edited: false, version: 1 };
    d.report_versions = [{ version: 1, generated_at: d.report.generated_at, correlated: false, edited: false }];
    await showTab(d);
    expect(button(SETTINGS)).toBeDefined();
    expect(others()).toEqual(['Utiliser Codex pour ce compte rendu']);
  });

  it('keeps the current display for another failure', async () => {
    mocks.getSettings.mockResolvedValue(settings('codex'));
    await showTab();
    expect(button('Réessayer')!.classList.contains('primary')).toBe(true);
    expect(button(SETTINGS)).toBeUndefined();
    expect(others()).toEqual([]);
    expect(target.textContent).not.toContain(KEPT);
  });

  it('only ever offers the local AI for a confidential meeting', async () => {
    capabilities.confidential_summary = true;
    capabilities.local_ready = true;
    await showTab(detail({ confidential: true }));
    expect(buttons().filter((b) => b.startsWith('Utiliser '))).toEqual([]);
    expect(button(SETTINGS)).toBeUndefined();
  });

  it('offers no other agent in a confidential project', async () => {
    capabilities.local_ready = true;
    mocks.getProject.mockResolvedValue({ confidential: true, agent: null });
    await showTab(detail({ project_id: 4 }));
    expect(others()).toEqual([]);
  });
});

describe('« Réunion terminée » when the summary’s agent is not installed', () => {
  async function showDialog() {
    app = mount(ContextDialog, { target, props: { meetingId: 'synthetic-nova', mode: 'ended', open: true } });
    await settle();
  }

  it('says so instead of offering to write now, and keeps « Plus tard »', async () => {
    await showDialog();
    expect(button('Rédiger maintenant')).toBeUndefined();
    expect(target.textContent).toContain('Claude Code n’est pas installé');
    expect(target.textContent).toContain(KEPT);
    expect(target.textContent).not.toContain('sinon elle part dans 10 minutes');
    expect(target.querySelector('textarea')).not.toBeNull();
    expect(button('Plus tard')!.disabled).toBe(false);
    button(SETTINGS)!.click();
    await settle();
    expect(location.hash).toBe('#/settings?section=agent');
    expect(mocks.reportNow).not.toHaveBeenCalled();
    expect(mocks.retryWithAgent).not.toHaveBeenCalled();
  });

  it('says that no agent is available when there is none at all', async () => {
    mocks.detectAgents.mockResolvedValue(AGENTS.filter((a) => a.id === 'claude-code' || a.id === 'local'));
    await showDialog();
    expect(target.textContent).toContain('Aucun agent IA n’est disponible');
  });

  it('keeps « Rédiger maintenant » when the agent is installed', async () => {
    mocks.getSettings.mockResolvedValue(settings('codex'));
    await showDialog();
    expect(button('Rédiger maintenant')).toBeDefined();
    expect(button(SETTINGS)).toBeUndefined();
  });
});
