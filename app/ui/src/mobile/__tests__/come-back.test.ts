// What the phone finds again once the system has closed the app: the pages, never what was typed in them.
import { flushSync } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { comeBack, followLeaving } from '../comeBack.svelte';
import { become, nav, push, resetNavigation, switchTab, topEntry, touched, type Page } from '../nav.svelte';

const START = new Date('2026-11-26T14:05:00+01:00');
let sight = 'visible';
let stop = () => {};
beforeEach(() => {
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

it.each([
  [59, 1],
  [61, 0],
  // The clock of the phone was set back.
  [-10, 0],
])('%i minutes later, %i page', (minutes, found) => {
  push({ kind: 'note', id: 3 });
  turns('hidden');
  opensAgain(minutes);
  expect(pages()).toHaveLength(found);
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

it.each(['', '{', '[]', '{"at":1}', 'null', `{"at":${START.getTime()},"tab":"notes"}`])('starts afresh when what was kept is « %s »', (kept) => {
  localStorage.setItem('khairan.phone.left', kept);
  comeBack();
  expect([nav.tab, pages()]).toEqual(['today', []]);
});
