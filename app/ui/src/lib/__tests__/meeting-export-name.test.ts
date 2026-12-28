// Saving a file from a meeting's page: the message names the file, whatever system wrote its path.
// Invented data only.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingDetail } from '../types';
import ReportTab from '../../routes/meeting/ReportTab.svelte';
import TranscriptTab from '../../routes/meeting/TranscriptTab.svelte';
import { toasts } from '../ui.svelte';

const mocks = vi.hoisted(() => ({
  saveExport: vi.fn<() => Promise<string>>(),
  suggestProject: async () => null,
  getMeetingContext: async () => ({
    meeting_id: 'atelier-lutins', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null,
  }),
}));
vi.mock('../api', () => ({
  isTauri: true,
  openExternal: async () => {},
  // Every other call answers an empty list.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const detail: MeetingDetail = {
  meeting: {
    id: 'atelier-lutins', title: 'Atelier des lutins', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
    ended_at: '2026-11-24T10:30:00+01:00', status: 'done', confidential: false, agent_provider: null,
    correlation: 'off', call_app: null, project_id: null,
  },
  speakers: [], notes: [], requests: [], refs: [], decisions: [], drafts: [], actions: [],
  report: { meeting_id: 'atelier-lutins', markdown: '# Atelier des lutins\n\nRien de bloquant.\n', generated_at: '2026-11-24T10:35:00+01:00', provider: null, model: null, correlated: false, edited: false, version: 1 },
  report_versions: [{ version: 1, generated_at: '2026-11-24T10:35:00+01:00', correlated: false, edited: false }],
};

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener: () => {}, removeEventListener: () => {} }));
  toasts.list = [];
  target = document.createElement('div');
  document.body.appendChild(target);
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
  vi.unstubAllGlobals();
});

async function settle() {
  flushSync();
  for (let i = 0; i < 6; i++) await tick();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

async function click(find: () => HTMLElement | undefined) {
  await settle();
  const button = find();
  expect(button).toBeDefined();
  button!.click();
  await settle();
}

describe.each([
  { tab: 'summary', Tab: ReportTab, menu: 'Exporter', entry: 'Enregistrer en Word…', name: '2026-11-24-atelier-des-lutins.docx' },
  { tab: 'transcript', Tab: TranscriptTab, menu: 'Exporter la transcription (apartés exclus)', entry: 'Sous-titres SRT…', name: '2026-11-24-atelier-des-lutins-transcription.srt' },
])('a file saved from the $tab', ({ Tab, menu, entry, name }) => {
  it.each([
    ['macOS and Linux', '/home/zoe/Documents/Comptes rendus/'],
    ['Windows', 'C:\\Users\\Zoé Martin\\Documents\\Comptes rendus\\'],
  ])('is named by its name alone on %s', async (_, folder) => {
    mocks.saveExport.mockResolvedValue(folder + name);
    component = mount(Tab, { target, props: { detail, reload: async () => {} } });
    await click(() => [...target.querySelectorAll<HTMLElement>('button')].find((b) => b.title === menu || b.ariaLabel === menu));
    await click(() => [...target.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((b) => b.textContent!.includes(entry)));
    expect(toasts.list.map((x) => x.text)).toEqual([`Enregistré : ${name}`]);
  });
});
