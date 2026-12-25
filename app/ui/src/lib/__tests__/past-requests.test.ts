import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import PastRequests from '../../routes/search/PastRequests.svelte';

const mocks = vi.hoisted(() => ({
  recentRequests: vi.fn(),
  handlers: new Map<string, (payload: unknown) => void>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: { recentRequests: mocks.recentRequests },
  openExternal: async () => {},
  onResync: () => () => {},
  onEvent: (name: string, handler: (payload: unknown) => void) => {
    mocks.handlers.set(name, handler);
    return () => mocks.handlers.delete(name);
  },
}));

let component: ReturnType<typeof mount> | null = null;
const target = document.body;

async function settle() {
  for (let i = 0; i < 4; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
}

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
});

describe('past requests (#1298)', () => {
  it('reads the list again when the meeting being listened to turns confidential', async () => {
    mocks.recentRequests.mockResolvedValue([]);
    const empty = createRawSnippet(() => ({ render: () => '<p>rien</p>' }));
    component = mount(PastRequests, { target, props: { empty } });
    await settle();
    expect(mocks.recentRequests).toHaveBeenCalledTimes(1);
    const live = (confidential: boolean) => mocks.handlers.get('steno://live')?.({ meeting: { confidential } });
    // The state ticks many times a second: only the switch reads again.
    live(false);
    await settle();
    expect(mocks.recentRequests).toHaveBeenCalledTimes(1);
    live(true);
    await settle();
    expect(mocks.recentRequests).toHaveBeenCalledTimes(2);
  });
});
