// #1343: the header of a meeting shows complete, without the audio or the series ever hiding or
// holding back the meeting itself. Invented data only.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingAudio, MeetingContext, MeetingDetail } from '../types';
import { player } from '../audioPlayer.svelte';
import { router } from '../router.svelte';
import MeetingDetailView from '../../routes/MeetingDetail.svelte';

const mocks = vi.hoisted(() => ({
  getMeeting: vi.fn(),
  getMeetingAudio: vi.fn(),
  getMeetingContext: vi.fn(),
  getSettings: async () => ({}),
  listReportTemplates: async () => [],
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as 'getMeeting'] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const ID = 'm-483';
const detail: MeetingDetail = {
  meeting: {
    id: ID, title: 'Point hebdo Atlas', title_source: null, started_at: '2026-11-24T10:00:00+01:00',
    ended_at: '2026-11-24T10:30:00+01:00', status: 'done', confidential: false, agent_provider: null,
    correlation: 'off', call_app: null, project_id: 3,
  },
  speakers: [], notes: [], requests: [], report: null, report_versions: [], refs: [],
  decisions: [], actions: [], drafts: [],
};
const kept: MeetingAudio = { meeting_id: ID, state: 'kept', bytes: 1000, duration_s: 60, mime: 'audio/wav', cuts: [], error: null, no_audio: [] };
const context = { meeting_id: ID, text: '', template: null, files: [], series: 's1', series_title: 'Point hebdo', series_project_id: null } as unknown as MeetingContext;

const after = <T>(ms: number, v: T) => () => new Promise<T>((r) => setTimeout(() => r(v), ms));
const sleep = (ms: number) => after(ms, undefined)();

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

const title = () => target.querySelector('h1')?.textContent;
const audioBar = () => target.querySelector('header .audiobar');
const seriesButton = () => [...target.querySelectorAll('header button')].find((b) => b.textContent?.includes('Rattacher toute la série'));

function open() {
  router.route = { path: `/meetings/${ID}`, parts: ['meetings', ID], query: {} };
  component = mount(MeetingDetailView, { target, props: { id: ID } });
  flushSync();
}

async function close() {
  if (component) await unmount(component);
  component = null;
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  player.audio = null;
  mocks.getMeeting.mockReset().mockImplementation(async () => detail);
  mocks.getMeetingAudio.mockReset().mockImplementation(async () => kept);
  mocks.getMeetingContext.mockReset().mockImplementation(async () => context);
});

afterEach(async () => {
  await close();
  target.remove();
});

describe('what the header of a meeting loads', () => {
  it('shows the meeting once, with its audio and its series', async () => {
    mocks.getMeetingAudio.mockImplementation(after(20, kept));
    mocks.getMeetingContext.mockImplementation(after(30, context));
    let first: { audio: boolean; series: boolean } | null = null;
    const seen = new MutationObserver(() => {
      if (!first && title()) first = { audio: !!audioBar(), series: !!seriesButton() };
    });
    seen.observe(target, { childList: true, subtree: true });
    open();
    await vi.waitFor(() => expect(audioBar()).not.toBeNull());
    seen.disconnect();
    expect(first).toEqual({ audio: true, series: true });
  });

  it('does not wait for a slow audio or series, which arrive later', async () => {
    mocks.getMeetingAudio.mockImplementation(after(600, kept));
    mocks.getMeetingContext.mockImplementation(after(600, context));
    open();
    await vi.waitFor(() => expect(title()).toBe('Point hebdo Atlas'), { timeout: 400 });
    expect(audioBar()).toBeNull();
    await vi.waitFor(() => expect(audioBar()).not.toBeNull());
    await vi.waitFor(() => expect(seriesButton()).toBeDefined());
  });

  it('shows the meeting when the audio and the series cannot be read', async () => {
    mocks.getMeetingAudio.mockImplementation(async () => {
      throw new Error('indisponible');
    });
    mocks.getMeetingContext.mockImplementation(async () => {
      throw new Error('indisponible');
    });
    // The header's own read, thrown at once rather than by a rejected promise: caught all the same.
    mocks.getMeetingContext.mockImplementationOnce(() => {
      throw new Error('indisponible');
    });
    open();
    await vi.waitFor(() => expect(title()).toBe('Point hebdo Atlas'));
    expect(audioBar()).toBeNull();
    expect(target.querySelector('.empty.full')).toBeNull();
  });

  it('gives the player nothing of a meeting left before its audio arrived', async () => {
    mocks.getMeetingAudio.mockImplementation(after(400, kept));
    open();
    await vi.waitFor(() => expect(title()).toBe('Point hebdo Atlas'));
    await close();
    await sleep(500);
    expect(player.audio).toBeNull();
  });
});
