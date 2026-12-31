import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LiveState, Meeting } from '../types';
import { live } from '../live.svelte';
import Tray from '../../routes/Tray.svelte';

// The quick panel says that listening has a problem, with the words of the Live screen (#1720):
// someone who starts listening from it may never open the main window.

vi.mock('../api', () => ({
  isTauri: true,
  openMain: () => {},
  openExternal: () => {},
  api: new Proxy({}, { get: (_, k: string) => async () => (k === 'getSettings' ? {} : k === 'liveState' || k === 'suggestProject' ? null : []) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const NOTICE = 'Tout ce que joue la même sortie audio est transcrit.';
const FAILURE = 'Synthetic failure';
const meeting = {
  id: 'synthetic-meeting-a', title: 'Synthetic meeting', title_source: 'user',
  started_at: '2026-01-01T00:00:00Z', ended_at: null, status: 'live', confidential: false,
  agent_provider: null, correlation: 'off', call_app: null, project_id: null,
} as Meeting;

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

function set(patch: Partial<LiveState>) {
  live.s = { ...live.s, ...patch };
  flushSync();
}

async function open(state: LiveState['state'] = 'listening', m: Meeting | null = meeting) {
  set({ meeting: m, state });
  component = mount(Tray, { target });
  for (let i = 0; i < 4; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

/** The messages on screen: what they say, their icon and whether they are errors. Screen readers' regions are not. */
const shown = () =>
  [...target.querySelectorAll('.now p.told, .now p.err')].map((p) => ({
    text: p.textContent!.trim(),
    error: p.classList.contains('err'),
    icon: p.querySelector('svg path')?.getAttribute('d'),
  }));
const notice = () => expect.objectContaining({ text: NOTICE, error: false });
const failure = () => expect.objectContaining({ text: FAILURE, error: true });

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  if (component) unmount(component);
  component = null;
  target.remove();
  live.s = { ...live.s, meeting: null, state: 'idle', capture_notice: null, last_error: null };
});

describe('menu bar panel: problems of the listening', () => {
  it('shows what else is transcribed, as information, until it is gone', async () => {
    await open();
    expect(shown()).toEqual([]);
    set({ capture_notice: NOTICE });
    expect(shown()).toEqual([notice()]);
    set({ capture_notice: null });
    expect(shown()).toEqual([]);
  });

  it('shows a failure, as an error, until it is gone', async () => {
    await open();
    set({ last_error: FAILURE });
    expect(shown()).toEqual([failure()]);
    set({ last_error: null });
    expect(shown()).toEqual([]);
  });

  it('shows both at once, each with its own icon', async () => {
    await open();
    set({ capture_notice: NOTICE, last_error: FAILURE });
    expect(shown()).toEqual([notice(), failure()]);
    const [a, b] = shown();
    expect(a.icon).toBeTruthy();
    expect(b.icon).toBeTruthy();
    expect(a.icon).not.toBe(b.icon);
  });

  it('keeps them while paused and while the listening ends', async () => {
    set({ capture_notice: NOTICE, last_error: FAILURE });
    await open('paused');
    expect(shown()).toEqual([notice(), failure()]);
    set({ state: 'processing' });
    expect(shown()).toEqual([notice(), failure()]);
  });

  // `LiveAnnouncer` reads them out already: a second live region would say them twice.
  it('does not announce them a second time', async () => {
    await open();
    set({ capture_notice: NOTICE, last_error: FAILURE });
    const lines = [...target.querySelectorAll('.now p.told, .now p.err')];
    expect(lines).toHaveLength(2);
    for (const line of lines) expect(line.closest('[role="alert"], [role="status"], [aria-live]')).toBeNull();
  });

  it('keeps saying how to stop, after the messages while there are some', async () => {
    await open();
    const hint = () => target.querySelectorAll('.now .stophint');
    expect(hint()).toHaveLength(1);
    set({ capture_notice: NOTICE, last_error: FAILURE });
    expect(hint()).toHaveLength(1);
    for (const line of target.querySelectorAll('.now p.told, .now p.err')) {
      expect(line.compareDocumentPosition(hint()[0]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    }
  });

  it('shows nothing when no meeting is going on', async () => {
    set({ capture_notice: NOTICE, last_error: FAILURE });
    await open('idle', null);
    expect(shown()).toEqual([]);
  });
});
