import { beforeEach, expect, test, vi } from 'vitest';

const calls: string[] = [];
let slow: Record<string, () => Promise<void>> = {};
vi.mock('../../lib/api', () => ({ api: {}, isTauri: true, fileBase64: async () => '' }));
vi.mock('@tauri-apps/api/core', () => ({
  invoke: async (cmd: string) => {
    calls.push(cmd);
    await slow[cmd]?.();
    calls.push(`${cmd} done`);
    return 0;
  },
}));

const { discardFiles, giveFiles } = await import('../intake');
const file = (name: string) => new File(['x'], name);
const later = () => new Promise<void>((r) => setTimeout(r, 20));

beforeEach(() => {
  calls.length = 0;
  slow = {};
});

test('a slow discard is over before the next files are given', async () => {
  slow = { import_discard: later };
  void discardFiles();
  await giveFiles([file('a.txt')], () => {}, () => true);
  expect(calls.slice(0, 3)).toEqual(['import_discard', 'import_discard done', 'import_begin']);
});

test('files given up add nothing to the next choice', async () => {
  let kept = true;
  slow = { import_add: later };
  const first = giveFiles([file('a.txt'), file('b.txt')], () => {}, () => kept);
  await vi.waitFor(() => expect(calls).toContain('import_add'), { interval: 1 });
  kept = false;
  void discardFiles();
  await giveFiles([file('c.txt')], () => {}, () => true);
  expect(await first).toBeNull();
  const again = calls.lastIndexOf('import_begin');
  expect(calls.slice(again).filter((c) => c === 'import_add')).toHaveLength(1);
  expect(calls.slice(0, again).filter((c) => c === 'import_add')).toHaveLength(1);
});
