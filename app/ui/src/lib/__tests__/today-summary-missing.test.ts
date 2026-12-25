import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingSummary } from '../types';
import { capabilities } from '../capabilities.svelte';
import Today from '../../routes/Today.svelte';

// The home screen finds again the recent meetings left without a summary (#1292): the core says
// which (`summary_missing`); the screen leaves out those no summary could be written for, and lets
// the user hide the ones it shows.

const mocks = vi.hoisted(() => ({
  listMeetings: vi.fn(),
  listMemoSummaries: vi.fn(),
  listActions: vi.fn(),
  upcoming: vi.fn(),
  getSettings: vi.fn(),
  detectAgents: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  openExternal: () => {},
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const day = (ago: number) => new Date(Date.now() - ago * 86_400_000).toISOString();
const meeting = (id: string, ago: number, extra: Partial<MeetingSummary> = {}) =>
  ({
    id, title: `Point ${id}`, status: 'done', started_at: day(ago), ended_at: day(ago), confidential: false,
    segment_count: 4, open_actions: 0, correlated: false, snippet: null, summary_missing: true, ...extra,
  }) as MeetingSummary;
const agent = (installed: boolean) => ({ id: 'codex', name: 'Codex', installed, error: null });

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;

async function settle() {
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function show(meetings: MeetingSummary[]) {
  mocks.listMeetings.mockImplementation(async (f: { limit?: number }) => (f.limit === 1 ? meetings.slice(0, 1) : meetings));
  if (component) unmount(component);
  component = mount(Today, { target });
  await settle();
}
const block = () => target.querySelector('section[aria-labelledby="nosum-h"]');
const titles = () => [...(block()?.querySelectorAll('li a .ti') ?? [])].map((e) => e.textContent?.trim());
const hide = () => [...block()!.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Masquer')!;

beforeEach(() => {
  localStorage.clear();
  target = document.createElement('div');
  document.body.appendChild(target);
  Object.assign(capabilities, { confidential_summary: false, local_ready: false });
  mocks.listMeetings.mockReset();
  mocks.listMemoSummaries.mockReset().mockResolvedValue({ memos: [], next: null, total: 0 });
  mocks.listActions.mockReset().mockResolvedValue([]);
  mocks.upcoming.mockReset().mockResolvedValue({ events: [], planned: [], with_notes: [], calendar: 'granted' });
  mocks.getSettings.mockReset().mockResolvedValue({ agent: { provider: 'codex', tiers: { summary: { agent: '' } } } });
  mocks.detectAgents.mockReset().mockResolvedValue([agent(true)]);
});
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
});

describe('meetings left without a summary', () => {
  it('reads the last seven days only', async () => {
    await show([]);
    const from = new Date();
    from.setDate(from.getDate() - 7);
    const pad = (n: number) => String(n).padStart(2, '0');
    expect(mocks.listMeetings).toHaveBeenCalledWith({ from: `${from.getFullYear()}-${pad(from.getMonth() + 1)}-${pad(from.getDate())}`, planned: false });
    expect(block()).toBeNull();
    expect(mocks.detectAgents).not.toHaveBeenCalled();
  });

  it('shows three at most, each opening its meeting, then the way to the list', async () => {
    await show([meeting('a', 0), meeting('b', 1), meeting('c', 2), meeting('d', 3)]);
    expect(titles()).toEqual(['Point a', 'Point b', 'Point c']);
    expect(block()!.querySelector('li a')!.getAttribute('href')).toBe('#/meetings/a');
    expect(block()!.querySelector('a[href="#/meetings"]')).not.toBeNull();
  });

  it('leaves out a meeting with its summary, without a sentence, or confidential without the local AI', async () => {
    await show([
      meeting('written', 0, { summary_missing: undefined }),
      meeting('silent', 0, { segment_count: 0 }),
      meeting('secret', 0, { confidential: true }),
      meeting('open', 0),
    ]);
    expect(titles()).toEqual(['Point open']);
    expect(block()!.querySelector('a[href="#/meetings"]')).toBeNull();
  });

  it('keeps a confidential meeting the local AI can write', async () => {
    Object.assign(capabilities, { confidential_summary: true, local_ready: true });
    await show([meeting('secret', 0, { confidential: true })]);
    expect(titles()).toEqual(['Point secret']);
  });

  it('is not shown when nothing can write a summary', async () => {
    mocks.detectAgents.mockResolvedValue([agent(false)]);
    await show([meeting('a', 0)]);
    expect(block()).toBeNull();
    capabilities.local_ready = true;
    await settle();
    expect(titles()).toEqual(['Point a']);
  });

  it('hides the meetings shown, for good, and comes back for a later one', async () => {
    await show([meeting('a', 1), meeting('b', 2)]);
    hide().click();
    await settle();
    expect(block()).toBeNull();
    await show([meeting('a', 1), meeting('b', 2)]);
    expect(block()).toBeNull();
    await show([meeting('later', 0), meeting('a', 1), meeting('b', 2)]);
    expect(titles()).toEqual(['Point later']);
  });
});
