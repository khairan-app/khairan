import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { TrashedMeeting } from '../types';
import { findTrashed, sayIfTrashed } from '../meetingTrash';
import MeetingTrash from '../../routes/meeting/MeetingTrash.svelte';
import { toasts } from '../ui.svelte';

const mocks = vi.hoisted(() => ({ listTrashedMeetings: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

/** A trash of 2,000 synthetic meetings, paged as the core does. */
const trash = Array.from({ length: 2000 }, (_, i) => ({
  id: `m-${i}`, title: `Synthetic meeting ${i}`, started_at: '2026-11-24T10:00:00+01:00', deleted_at: '2026-11-25T10:00:00Z',
  confidential: false, project_id: null, status: 'done',
})) as unknown as TrashedMeeting[];
mocks.listTrashedMeetings.mockImplementation(async (o: { limit?: number; offset?: number } = {}) => ({
  meetings: trash.slice(o.offset ?? 0, (o.offset ?? 0) + Math.min(o.limit ?? 50, 200)),
  total: trash.length,
}));

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

let component: ReturnType<typeof mount> | null = null;
afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  document.body.innerHTML = '';
  toasts.list = [];
  mocks.listTrashedMeetings.mockClear();
});

describe('the meetings trash', () => {
  it('asks for one page of a long trash, and the next one when asked', async () => {
    component = mount(MeetingTrash, { target: document.body });
    await settle();
    const rows = () => document.querySelectorAll('[data-trashed-meeting]').length;
    expect(rows()).toBe(100);
    expect(mocks.listTrashedMeetings.mock.calls).toEqual([[{ limit: 100, offset: 0 }]]);
    [...document.querySelectorAll('button')].find((b) => b.textContent?.includes('plus anciennes'))!.click();
    await settle();
    expect(rows()).toBe(200);
    expect(mocks.listTrashedMeetings).toHaveBeenLastCalledWith({ limit: 100, offset: 100 });
  });

  it('finds a meeting beyond the first page, and says nothing of one that is not there', async () => {
    expect((await findTrashed('m-1500'))?.title).toBe('Synthetic meeting 1500');
    expect(await findTrashed('unknown')).toBeNull();
    await sayIfTrashed('unknown');
    expect(toasts.list).toEqual([]);
    await sayIfTrashed('m-3');
    expect(toasts.list[0].text).toBe('Cette réunion est dans la corbeille.');
    expect(toasts.list[0].action?.label).toBe('Ouvrir la corbeille');
  });
});
