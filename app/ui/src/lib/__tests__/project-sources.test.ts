import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, Decision, ProjectDetail } from '../types';
import { parseHash, router } from '../router.svelte';
import { setLang } from '../i18n.svelte';
import ProjectDetailScreen from '../../routes/ProjectDetail.svelte';

// The project page links each decision and action to the sentences it comes from (#1099).

const mocks = vi.hoisted(() => ({ getProject: vi.fn(), getSettings: vi.fn(), listActions: vi.fn(), listDecisions: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing (lists are empty).
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(list|detect)/.test(k) ? [] : null)) }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: () => {},
}));

const project = {
  id: 1, name: 'Atelier Pivoine', context: '', template: null, archived: false,
  created_at: '2026-01-05T09:00:00Z', updated_at: null, retention_days: null, files: [], series: [],
} as unknown as ProjectDetail;

const source = { segment_ids: [3, 4], t0: 12, t1: 30 };
const sourced: Action = { id: 1, meeting_id: 'm1', owner: 'Inès Garnier', text: 'Relancer le fournisseur', due: null, status: 'open', meeting_title: 'Point Cygne', meeting_started_at: '2026-11-30T09:00:00+01:00', source };
const plain: Action = { ...sourced, id: 2, text: 'Mettre à jour la maquette', source: undefined };
const decided: Decision = { id: 7, meeting_id: 'm1', text: 'Garder Postgres pour la facturation', created_at: '2026-11-30T10:00:00+01:00', meeting_title: 'Point Cygne', source };
const undecided: Decision = { ...decided, id: 8, text: 'Reporter la migration', source: undefined };

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
const links = () => [...target.querySelectorAll<HTMLAnchorElement>('a[href="#/meetings/m1?tab=transcript&segment=3&sources=3,4"]')];

async function open(tab: string) {
  router.route = parseHash(`#/projects/1?tab=${tab}`);
  app = mount(ProjectDetailScreen, { target, props: { id: 1 } });
  await settle();
}

beforeEach(() => {
  setLang('fr');
  mocks.getProject.mockResolvedValue(project);
  mocks.getSettings.mockResolvedValue({ privacy: {}, report: {}, agent: {} });
  mocks.listActions.mockResolvedValue([sourced, plain]);
  mocks.listDecisions.mockResolvedValue([decided, undecided]);
  target = document.createElement('div');
  document.body.appendChild(target);
});
afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
  vi.clearAllMocks();
});

describe('ProjectDetail: sources', () => {
  it('links the project page decisions and actions to their sources', async () => {
    await open('actions');
    // Actions then decisions, on one tab (#1295).
    expect(links().map((a) => a.getAttribute('aria-label'))).toEqual([
      'Voir dans la transcription : Relancer le fournisseur',
      'Voir dans la transcription : Garder Postgres pour la facturation',
    ]);
    expect(links()[0].closest('label')).toBeNull();
    expect(target.querySelectorAll('.src')).toHaveLength(2);
    expect(target.querySelector('button.play')).toBeNull();
  });
});
