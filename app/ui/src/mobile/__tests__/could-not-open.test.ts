import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const native = vi.hoisted(() => ({ loadAgain: vi.fn(), shareLog: vi.fn(), startAgain: vi.fn() }));
vi.mock('../native', () => native);

import { toasts } from '../../lib/ui.svelte';
import CouldNotOpen from '../components/CouldNotOpen.svelte';

let page: ReturnType<typeof mount>;
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent === name)!;

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  page = mount(CouldNotOpen, { target: document.body, props: { why: 'disque plein' } });
});
afterEach(async () => {
  await unmount(page);
  vi.useRealTimers();
});

it('a second try that fails says why this time, once it was seen to be tried', async () => {
  expect(document.body.textContent).toContain('Disque plein');
  native.startAgain.mockRejectedValue(new Error('téléphone verrouillé'));
  button('Réessayer').click();
  flushSync();
  expect(button('Ouverture…').getAttribute('aria-busy')).toBe('true');
  // Touched again meanwhile: once is enough.
  button('Ouverture…').click();
  await vi.advanceTimersByTimeAsync(400);
  expect(button('Ouverture…')).toBeDefined();
  await vi.advanceTimersByTimeAsync(200);
  flushSync();
  expect(document.body.textContent).toContain('Téléphone verrouillé');
  expect(document.body.textContent).not.toContain('Disque plein');
  expect(button('Réessayer').getAttribute('aria-busy')).toBe('false');
  expect(native.startAgain).toHaveBeenCalledOnce();
  expect(native.loadAgain).not.toHaveBeenCalled();
});

it('once Khairan is open, the page starts over: all it had asked for has failed', async () => {
  let open = () => {};
  native.startAgain.mockReturnValue(new Promise<void>((done) => (open = done)));
  button('Réessayer').click();
  await vi.advanceTimersByTimeAsync(5000);
  expect(native.loadAgain).not.toHaveBeenCalled();
  open();
  await vi.advanceTimersByTimeAsync(0);
  expect(native.loadAgain).toHaveBeenCalledOnce();
});

it('back on the screen, it tries by itself: room was made, or the phone unlocked', async () => {
  native.startAgain.mockResolvedValue(undefined);
  const seen = vi.spyOn(document, 'visibilityState', 'get');
  seen.mockReturnValue('hidden');
  document.dispatchEvent(new Event('visibilitychange'));
  expect(native.startAgain).not.toHaveBeenCalled();
  seen.mockReturnValue('visible');
  document.dispatchEvent(new Event('visibilitychange'));
  await vi.advanceTimersByTimeAsync(0);
  expect(native.loadAgain).toHaveBeenCalledOnce();
  seen.mockRestore();
});

it('a log that cannot be given says so', async () => {
  native.shareLog.mockRejectedValue(new Error('le journal est vide'));
  button('Envoyer le journal technique').click();
  await vi.advanceTimersByTimeAsync(0);
  expect(toasts.list.map((t) => t.text)).toEqual(['le journal est vide']);
});
