// How long a meeting has lasted, to the second.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Since from '../components/Since.svelte';

const BEGAN = '2026-11-26T13:52:56.300Z';
let sees: DocumentVisibilityState = 'visible';
const looks = (state: DocumentVisibilityState) => {
  sees = state;
  document.dispatchEvent(new Event('visibilitychange'));
  flushSync();
};
let drawn: ReturnType<typeof mount> | null = null;
const draw = (from: string) => {
  drawn = mount(Since, { target: document.body, props: { from } });
  flushSync();
};
/** What is seen, and what a screen reader says instead. */
const reads = () => document.body.querySelector('[aria-hidden]')?.textContent ?? '';
const says = () => document.body.querySelector('.sr-only')?.textContent ?? '';
const after = (ms: number) => {
  vi.advanceTimersByTime(ms);
  flushSync();
};
beforeEach(() => {
  sees = 'visible';
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(() => sees);
  vi.useFakeTimers({ now: Date.parse(BEGAN) + 724_100 });
});
afterEach(async () => {
  if (drawn) await unmount(drawn);
  drawn = null;
  document.body.innerHTML = '';
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('since a meeting began', () => {
  it('changes as each second is over, not a second after the page opened', () => {
    draw(BEGAN);
    expect(reads()).toBe('12:04');
    after(899);
    expect(reads()).toBe('12:04');
    after(1);
    expect(reads()).toBe('12:05');
    expect(says()).toMatch(/^12\smin\s5\ss$/);
    after(60_000);
    expect(reads()).toBe('13:05');
    after(3_600_000);
    expect(reads()).toBe('1:13:05');
  });

  it('does nothing while nobody sees it, and is right as soon as it is seen again', () => {
    draw(BEGAN);
    looks('hidden');
    expect(vi.getTimerCount()).toBe(0);
    after(60_000);
    looks('visible');
    expect(reads()).toBe('13:04');
    after(1000);
    expect(reads()).toBe('13:05');
  });

  it('says nothing of a date that is none, and is never negative', () => {
    draw('');
    expect(document.body.textContent).toBe('');
    expect(vi.getTimerCount()).toBe(0);
    draw(new Date(Date.now() + 5000).toISOString());
    expect(reads()).toBe('00:00');
  });
});
