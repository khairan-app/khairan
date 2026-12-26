import { beforeEach, describe, expect, it, vi } from 'vitest';
import { navigate, openedId } from '../../lib/router.svelte';
import { back, become, guardLeave, layerOpen, nav, openLayer, pop, push, resetNavigation, startNavigation, switchTab, topEntry } from '../nav.svelte';

beforeEach(() => {
  resetNavigation();
  startNavigation();
});
const kinds = () => nav.piles[nav.tab].map((e) => e.page.kind);

describe('the pages of the phone app', () => {
  it('keeps the pile of each tab', async () => {
    push({ kind: 'settings' });
    await switchTab('notes');
    push({ kind: 'note', id: 3 });
    await switchTab('today');
    expect(kinds()).toEqual(['settings']);
    await switchTab('notes');
    expect(kinds()).toEqual(['note']);
  });

  it('going back closes the layer, then the page, then comes to Today, then leaves the app', async () => {
    await switchTab('notes');
    push({ kind: 'note', id: 3 });
    const close = vi.fn();
    const gone = openLayer(() => {
      close();
      gone();
    });
    expect(back()).toBe(true);
    expect(close).toHaveBeenCalledOnce();
    expect(layerOpen()).toBe(false);
    expect(back()).toBe(true);
    await Promise.resolve();
    expect(kinds()).toEqual([]);
    expect(back()).toBe(true);
    expect(nav.tab).toBe('today');
    expect(back()).toBe(false);
  });

  it('a page that does not let go stays', async () => {
    push({ kind: 'note', id: 3 });
    const off = guardLeave(topEntry()!.key, async () => false);
    expect(await pop()).toBe(false);
    expect(kinds()).toEqual(['note']);
    off();
    expect(await pop()).toBe(true);
    expect(kinds()).toEqual([]);
  });

  it('asks a page once, however many times back is pressed', async () => {
    push({ kind: 'note', id: 3 });
    let answer!: (v: boolean) => void;
    const guard = vi.fn(() => new Promise<boolean>((r) => (answer = r)));
    guardLeave(topEntry()!.key, guard);
    const first = pop();
    expect(await pop()).toBe(false);
    expect(guard).toHaveBeenCalledOnce();
    answer(true);
    expect(await first).toBe(true);
  });

  it('the same tap twice opens one page', () => {
    push({ kind: 'meeting', id: 'a' });
    push({ kind: 'meeting', id: 'a' });
    expect(kinds()).toEqual(['meeting']);
  });

  it('a second tap on a tab comes back to its list, then says so', async () => {
    push({ kind: 'settings' });
    push({ kind: 'settings', part: 'about' });
    expect(await switchTab('today')).toBe('root');
    expect(kinds()).toEqual([]);
    expect(await switchTab('today')).toBe('top');
  });

  it('reads the addresses the shared code gives', () => {
    navigate('/notes/12?find=vis');
    expect(topEntry()!.page).toEqual({ kind: 'note', id: 12, find: 'vis' });
    expect(openedId('notes')).toBe('12');
    expect(openedId('meetings')).toBeUndefined();
    navigate('/meetings/m1?tab=transcript&segment=41');
    expect(topEntry()!.page).toEqual({ kind: 'meeting', id: 'm1', segment: 41 });
    navigate('/notes/new?project=2');
    expect(topEntry()!.page).toEqual({ kind: 'note', id: null, project: 2, folder: null });
    expect(openedId('notes')).toBe('new');
    navigate('/projects/2');
    expect([nav.tab, nav.meetingsProject]).toEqual(['meetings', 2]);
  });

  it('« the list » from a page of the list is the page before it', async () => {
    push({ kind: 'search' });
    navigate('/notes/12');
    navigate('/notes');
    await Promise.resolve();
    expect([nav.tab, ...kinds()]).toEqual(['today', 'search']);
    navigate('/notes');
    expect(nav.tab).toBe('notes');
  });

  it('a new note keeps its page once it has a number', () => {
    push({ kind: 'note', id: null });
    const { key } = topEntry()!;
    become(key, { kind: 'note', id: 40 });
    expect(topEntry()).toEqual({ key, page: { kind: 'note', id: 40 } });
  });
});
