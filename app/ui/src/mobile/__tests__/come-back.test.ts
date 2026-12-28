// What the phone finds again once the system has closed the app: the pages, never what was typed in them.
import { flushSync } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { awaitPhoto, comeBack, followLeaving } from '../comeBack.svelte';
import { photoLeft } from '../native';
import { become, nav, push, resetNavigation, switchTab, topEntry, touched, type Page } from '../nav.svelte';

// Its camera is an app of its own.
vi.hoisted(() => history.replaceState(null, '', '/?os=android'));
vi.mock('../native', async (real) => ({ ...(await real<typeof import('../native')>()), photoLeft: vi.fn(async () => null) }));

const START = new Date('2026-11-26T14:05:00+01:00');
let sight = 'visible';
let stop = () => {};
beforeEach(() => {
  vi.mocked(photoLeft).mockClear();
  localStorage.clear();
  sight = 'visible';
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => sight });
  vi.useFakeTimers({ now: START, toFake: ['Date'] });
  resetNavigation();
  stop = followLeaving();
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
const turns = (state: 'visible' | 'hidden') => {
  sight = state;
  document.dispatchEvent(new Event('visibilitychange'));
  flushSync();
};
/** The system closes the app `minutes` after it went out of sight, and the user opens it. */
const opensAgain = (minutes = 5) => {
  stop();
  vi.setSystemTime(Date.now() + minutes * 60_000);
  sight = 'visible';
  resetNavigation();
  comeBack();
};
const pages = (tab = nav.tab) => nav.piles[tab].map((e) => e.page);

it('finds the tab, and the pages of each', async () => {
  push({ kind: 'settings' });
  push({ kind: 'settings', part: 'about' });
  await switchTab('notes');
  push({ kind: 'note', id: 3 });
  turns('hidden');
  opensAgain();
  expect(nav.tab).toBe('notes');
  expect(pages()).toEqual([{ kind: 'note', id: 3 }]);
  expect(pages('today')).toEqual([{ kind: 'settings' }, { kind: 'settings', part: 'about' }]);
  expect(topEntry()?.page).toEqual({ kind: 'note', id: 3 });
  expect(new Set(Object.values(nav.piles).flatMap((pile) => pile.map((e) => e.key))).size).toBe(3);
  // Read once.
  resetNavigation();
  comeBack();
  expect([nav.tab, pages()]).toEqual(['today', []]);
});

it('keeps nothing that was typed or chosen, and never opens the camera by itself', async () => {
  const words = { query: 'augmentation', find: 'salaire' };
  const left: Page[] = [{ kind: 'search', query: words.query }, { kind: 'note', id: 3, find: words.find }, { kind: 'import', folder: 2 }, { kind: 'link' }];
  for (const page of left) push(page);
  await switchTab('meetings');
  push({ kind: 'meeting', id: 'point', question: 'q1' });
  turns('hidden');
  const kept = JSON.stringify({ ...localStorage });
  for (const word of Object.values(words)) expect(kept).not.toContain(word);
  opensAgain();
  expect(pages('today')).toEqual([{ kind: 'note', id: 3 }]);
  expect(pages()).toEqual([{ kind: 'meeting', id: 'point' }]);
});

it('a new note is found once it is saved, after the app has gone', () => {
  push({ kind: 'note', id: null });
  turns('hidden');
  become(topEntry()!.key, { kind: 'note', id: 12 });
  flushSync();
  opensAgain();
  expect(pages()).toEqual([{ kind: 'note', id: 12 }]);
});

it('a note that opened the camera comes back to wait for its photo, a new one too', () => {
  const since = START.getTime();
  push({ kind: 'note', id: 3, find: 'salaire' });
  push({ kind: 'note', id: null, folder: 2, start: 'photo' });
  awaitPhoto(topEntry()!.key, 0);
  turns('hidden');
  opensAgain();
  expect(pages()).toEqual([{ kind: 'note', id: 3 }, { kind: 'note', id: null, folder: 2, photo: { at: 0, since } }]);
  // It asks for it itself: the photo is not thrown away before.
  expect(photoLeft).not.toHaveBeenCalled();
});

it('waits for no photo once it came, or once the user took none', () => {
  push({ kind: 'note', id: 3 });
  const { key } = topEntry()!;
  awaitPhoto(key, 14);
  // Another page has nothing to say of it.
  awaitPhoto(key + 1, null);
  turns('hidden');
  opensAgain();
  expect(pages()).toEqual([{ kind: 'note', id: 3, photo: { at: 14, since: START.getTime() } }]);
  stop = followLeaving();
  awaitPhoto(key, null);
  turns('hidden');
  opensAgain();
  expect(pages()).toEqual([{ kind: 'note', id: 3 }]);
  // Nothing is left of it outside the app's data.
  expect(photoLeft).toHaveBeenCalledExactlyOnceWith(null);
});

it.each([
  [59, 1],
  [61, 0],
  // The clock of the phone was set back.
  [-10, 0],
])('%i minutes later, %i page', (minutes, found) => {
  push({ kind: 'note', id: 3 });
  awaitPhoto(topEntry()!.key, 0);
  turns('hidden');
  opensAgain(minutes);
  expect(pages()).toHaveLength(found);
  // With no page to ask for its photo, it is thrown away.
  expect(photoLeft).toHaveBeenCalledTimes(1 - found);
});

it('looked at again meanwhile, it was not closed out of sight: it starts afresh', () => {
  push({ kind: 'note', id: 3 });
  turns('hidden');
  turns('visible');
  opensAgain();
  expect(pages()).toEqual([]);
});

it('started by the system, out of sight, then closed once more, it is still where the user left it', () => {
  push({ kind: 'note', id: 3 });
  turns('hidden');
  const starts = (state: 'visible' | 'hidden') => {
    stop();
    resetNavigation();
    sight = state;
    comeBack();
    stop = followLeaving();
  };
  starts('hidden');
  starts('hidden');
  expect(pages()).toEqual([{ kind: 'note', id: 3 }]);
  turns('visible');
  starts('visible');
  expect(pages()).toEqual([]);
});

it('with a list and a page side by side, finds the one last touched', async () => {
  await switchTab('notes');
  push({ kind: 'note', id: 3 });
  touched(0);
  turns('hidden');
  opensAgain();
  expect(topEntry()).toBeUndefined();
  expect(pages()).toEqual([{ kind: 'note', id: 3 }]);
});

it('on Android the app keeps it itself, for a phone that closes it at once', () => {
  let kept = '';
  vi.stubGlobal('khairanLeft', { read: () => kept, keep: (text: string) => void (kept = text) });
  push({ kind: 'note', id: 3 });
  turns('hidden');
  expect(localStorage).toHaveLength(0);
  opensAgain();
  expect(pages()).toEqual([{ kind: 'note', id: 3 }]);
  // Read once.
  expect(kept).toBe('');
});

it.each([null, '', '{', '[]', '{"at":1}', 'null', `{"at":${START.getTime()},"tab":"notes"}`])('starts afresh when what was kept is « %s »', (kept) => {
  if (kept !== null) localStorage.setItem('khairan.phone.left', kept);
  comeBack();
  expect([nav.tab, pages()]).toEqual(['today', []]);
  // No photo is left outside the app's data either.
  expect(photoLeft).toHaveBeenCalledExactlyOnceWith(null);
});
