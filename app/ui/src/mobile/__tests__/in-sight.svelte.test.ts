// The meeting that is on the screen: the phone need not tell anything of it any more.
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const phone = vi.hoisted(() => ({ seen: [] as string[], visible: 'visible' }));
vi.mock('../recording.svelte', () => {
  const rec = $state({ open: false, meeting: null as { id: string } | null });
  const parts = $state({ one: 'notes', beside: 'notes' });
  return { rec, parts };
});
vi.mock('../native', async (real) => ({ ...(await real<typeof import('../native')>()), meetingSeen: (id: string) => (phone.seen.push(id), Promise.resolve()) }));

import { followSight, inSight } from '../inSight.svelte';
import { onTop, push, resetNavigation, switchTab } from '../nav.svelte';
import { parts, rec as recorded } from '../recording.svelte';
import { layout } from '../room.svelte';

const rec = recorded as { open: boolean; meeting: { id: string } | null };
let stop = () => {};
beforeEach(() => {
  Object.assign(phone, { seen: [], visible: 'visible' });
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => phone.visible });
  resetNavigation();
  Object.assign(rec, { open: false, meeting: null });
  Object.assign(parts, { one: 'notes', beside: 'notes' });
  layout.two = false;
});
afterEach(() => stop());

/** What the phone is told to take back once `act` is done. */
function after(act: () => unknown): string[] {
  phone.seen = [];
  act();
  flushSync();
  return phone.seen;
}
const turns = (visible: string) => () => {
  phone.visible = visible;
  document.dispatchEvent(new Event('visibilitychange'));
};
const starts = () => (stop = followSight());

describe('what was told of a meeting is read', () => {
  it('once its page is open, and when the app comes back to it', () => {
    expect(after(starts)).toEqual([]);
    expect(after(() => push({ kind: 'meeting', id: 'point' }))).toEqual(['point']);
    expect(after(turns('hidden'))).toEqual([]);
    expect(after(turns('visible'))).toEqual(['point']);
    // Another page above it, then nothing more to come back to.
    expect(after(() => push({ kind: 'note', id: 3 }))).toEqual([]);
    expect(after(turns('visible'))).toEqual([]);
    expect(inSight()).toBeUndefined();
  });

  it('not while the app is out of sight', () => {
    phone.visible = 'hidden';
    after(starts);
    expect(after(() => push({ kind: 'meeting', id: 'point' }))).toEqual([]);
    expect(after(turns('visible'))).toEqual(['point']);
  });

  it('on the tab that is shown', async () => {
    after(starts);
    push({ kind: 'meeting', id: 'point' });
    await switchTab('notes');
    expect(after(() => {})).toEqual([]);
    expect(inSight()).toBeUndefined();
  });

  it('no more once stopped', () => {
    after(starts);
    stop();
    expect(after(() => push({ kind: 'meeting', id: 'point' }))).toEqual([]);
    expect(after(turns('visible'))).toEqual([]);
  });
});

describe('while a meeting is recorded', () => {
  beforeEach(() => void (rec.meeting = { id: 'direct' }));

  it.each([
    ['alone', false, 'one'],
    ['beside what is said', true, 'beside'],
  ] as const)('its questions are read where they are shown, %s', (_, two, where) => {
    layout.two = two;
    after(starts);
    expect(after(() => (rec.open = true))).toEqual([]);
    expect(after(() => (parts[where] = 'ask'))).toEqual(['direct']);
    expect(after(turns('visible'))).toEqual(['direct']);
    expect(after(() => (rec.open = false))).toEqual([]);
    expect(inSight()).toBeUndefined();
  });

  it('the page of another one is under it', () => {
    push({ kind: 'meeting', id: 'point' });
    rec.open = true;
    expect(inSight()).toBeUndefined();
    parts.one = 'ask';
    expect(inSight()).toBe('direct');
    rec.open = false;
    expect(inSight()).toBe('point');
    onTop();
  });
});
