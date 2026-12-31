import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingDetail } from '../types';
import { router } from '../router.svelte';
import { projects } from '../projects.svelte';
import { toasts } from '../ui.svelte';
import MeetingDetailView from '../../routes/MeetingDetail.svelte';

const mocks = vi.hoisted(() => ({
  getMeeting: vi.fn(),
  getTranscript: vi.fn(),
  getMeetingContext: vi.fn(),
  listTrashedMeetings: vi.fn(),
  // What the summary section reads.
  getSettings: async () => ({}),
  listReportTemplates: async () => [],
  handlers: {} as Record<string, ((p: unknown) => void)[]>,
}));
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing: only these are counted.
  api: new Proxy(
    {},
    { get: (_, k: string) => (k in mocks && k !== 'handlers' ? mocks[k as 'getMeeting'] : async () => null) },
  ),
  onEvent: (name: string, fn: (p: unknown) => void) => {
    (mocks.handlers[name] ??= []).push(fn);
    return () => {
      mocks.handlers[name] = mocks.handlers[name].filter((f) => f !== fn);
    };
  },
  onResync: () => () => {},
}));

const ID = 'm-483';

const detail = (title = 'Point hebdo Atlas'): MeetingDetail => ({
  meeting: {
    id: ID, title, title_source: null, started_at: '2026-11-24T10:00:00+01:00',
    ended_at: '2026-11-24T10:30:00+01:00', status: 'done', confidential: false, agent_provider: null,
    correlation: 'off', call_app: null, project_id: null,
  },
  speakers: [], notes: [], requests: [], report: null, report_versions: [], refs: [],
  decisions: [], actions: [], drafts: [],
});

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

/** What another part of the app does: some meeting (maybe another one) changed. */
async function emit(name: string, payload: unknown = null) {
  for (const fn of mocks.handlers[name] ?? []) fn(payload);
  await settle();
}

async function open(tab: string) {
  router.route = { path: `/meetings/${ID}`, parts: ['meetings', ID], query: { tab } };
  component = mount(MeetingDetailView, { target, props: { id: ID } });
  await settle();
}

const title = () => target.querySelector('h1')?.textContent;

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  mocks.handlers = {};
  mocks.getMeeting.mockReset().mockImplementation(async () => detail());
  mocks.getTranscript.mockReset().mockImplementation(async () => []);
  mocks.getMeetingContext.mockReset().mockImplementation(async () => ({ meeting_id: ID, text: '', template: null, files: [] }));
  mocks.listTrashedMeetings.mockReset().mockImplementation(async () => ({ meetings: [], total: 0 }));
  toasts.list = [];
  projects.list = [];
  projects.loaded = true;
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('a meetings event while a meeting is open', () => {
  it('does not refetch the whole transcript', async () => {
    await open('transcript');
    expect(mocks.getTranscript).toHaveBeenCalledTimes(1);

    await emit('steno://meetings');
    await emit('steno://meetings');
    await emit('steno://meetings');

    expect(mocks.getMeeting).toHaveBeenCalledTimes(4);
    expect(mocks.getTranscript).toHaveBeenCalledTimes(1);
  });

  it('keeps the newest answer when an older one arrives late', async () => {
    await open('transcript');
    let slow!: (d: MeetingDetail) => void;
    mocks.getMeeting
      .mockImplementationOnce(() => new Promise<MeetingDetail>((r) => (slow = r)))
      .mockImplementationOnce(async () => detail('Point hebdo Atlas (renommé)'));

    await emit('steno://meetings');
    await emit('steno://meetings');
    expect(title()).toBe('Point hebdo Atlas (renommé)');

    slow(detail('Ancien titre'));
    await settle();
    expect(title()).toBe('Point hebdo Atlas (renommé)');
  });

  it('keeps the page and shows a toast when a reload fails', async () => {
    await open('transcript');
    mocks.getMeeting.mockImplementationOnce(async () => {
      throw new Error('base occupée');
    });

    await emit('steno://meetings');

    expect(title()).toBe('Point hebdo Atlas');
    expect(target.querySelector('.empty.full')).toBeNull();
    expect(toasts.list.map((x) => [x.text, x.kind])).toEqual([['base occupée', 'err']]);
  });

  it('goes on saying that the text is still to be written when that cannot be read again', async () => {
    const context = { meeting_id: ID, text: '', template: null, files: [] };
    mocks.getMeetingContext.mockImplementation(async () => ({ ...context, recorded_here: { text: 'failed', error: 'modèle absent' } }));
    const retry = () => [...target.querySelectorAll('button')].some((b) => b.textContent === 'Réessayer');
    await open('transcript');
    expect(retry()).toBe(true);

    mocks.getMeetingContext.mockImplementation(async () => {
      throw new Error('base occupée');
    });
    await emit('steno://meetings');
    expect(retry()).toBe(true);

    mocks.getMeetingContext.mockImplementation(async () => context);
    await emit('steno://meetings');
    expect(retry()).toBe(false);
  });

  it('says the meeting is in the trash when it goes there while its page is open', async () => {
    await open('transcript');
    mocks.getMeeting.mockImplementation(async () => {
      throw new Error('réunion introuvable');
    });
    mocks.listTrashedMeetings.mockImplementation(async () => ({
      meetings: [{ ...detail().meeting, deleted_at: '2026-11-25T10:00:00Z' }], total: 1,
    }));

    await emit('steno://meetings');
    await emit('steno://meetings');

    expect(target.querySelector('.empty.full h2')?.textContent).toBe('Cette réunion est dans la corbeille');
    expect(toasts.list).toEqual([]);

    // « Annuler », or a restoration from another window.
    mocks.getMeeting.mockImplementation(async () => detail());
    await emit('steno://meetings');
    expect(title()).toBe('Point hebdo Atlas');
    expect(target.querySelector('.empty.full')).toBeNull();
  });

  it('still shows the error page when the first load fails', async () => {
    mocks.getMeeting.mockImplementationOnce(async () => {
      throw new Error('réunion introuvable');
    });
    await open('transcript');

    expect(target.querySelector('.empty.full h2')?.textContent).toBe('réunion introuvable');
    expect(toasts.list).toEqual([]);
  });
});
