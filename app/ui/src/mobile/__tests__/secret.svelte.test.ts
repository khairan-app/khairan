import { flushSync } from 'svelte';
import { beforeEach, expect, it } from 'vitest';
import { push, resetNavigation, setTwo, switchTab, topEntry, touched, viewOf } from '../nav.svelte';
import { secretPage, secretShown } from '../secret.svelte';

beforeEach(resetNavigation);

it('a confidential note stays hidden in the list of open apps beside a search opened from it', async () => {
  setTwo(true);
  await switchTab('notes');
  push({ kind: 'note', id: 3 });
  const { key } = topEntry()!;
  const stop = $effect.root(() => secretPage(key, () => true));
  flushSync();
  expect(secretShown()).toBe(true);
  // The name of somebody, in the note: the search is the list, and the note is still beside it.
  push({ kind: 'search', query: 'Camille' });
  expect(viewOf('notes')).toEqual({ list: 1, page: 0 });
  expect(secretShown()).toBe(true);
  // Folded, the search has the screen, and unfolding would show the note again.
  setTwo(false);
  touched(topEntry()!.key);
  expect(secretShown()).toBe(true);
  // Something else is opened from the search: the note is under it, out of sight whatever the phone does.
  push({ kind: 'note', id: 4 });
  expect(secretShown()).toBe(false);
  setTwo(true);
  expect(secretShown()).toBe(false);
  stop();
});
