import { beforeEach, describe, expect, it, vi } from 'vitest';
import { navigate, openedId } from '../../lib/router.svelte';
import { back, become, guardLeave, layerOpen, nav, onTop, openLayer, pop, push, resetNavigation, setTwo, startNavigation, switchTab, topEntry, touched, viewOf, wayBack } from '../nav.svelte';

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

describe('two pages side by side', () => {
  /** What shows: the list, and the page beside it. */
  const show = () => {
    const { list, page } = viewOf(nav.tab);
    const name = (i: number | null) => {
      if (i === null) return null;
      if (i < 0) return nav.tab;
      const p = nav.piles[nav.tab][i].page;
      return 'id' in p ? `${p.kind} ${p.id}` : 'part' in p ? `${p.kind} ${p.part}` : p.kind;
    };
    return [name(list), name(page)];
  };
  const open = (id: number) => push({ kind: 'note', id });

  it('shows the list on the left and what was opened from it on the right', async () => {
    setTwo(true);
    expect(show()).toEqual([null, 'today']);
    await switchTab('notes');
    expect(show()).toEqual(['notes', null]);
    open(3);
    expect(show()).toEqual(['notes', 'note 3']);
  });

  it('an unfolded phone puts what filled its screen on the right, folded again it keeps it', async () => {
    await switchTab('notes');
    open(3);
    expect(show()).toEqual([null, 'note 3']);
    const { key } = topEntry()!;
    setTwo(true);
    expect(show()).toEqual(['notes', 'note 3']);
    setTwo(false);
    expect(show()).toEqual([null, 'note 3']);
    expect(topEntry()!.key).toBe(key);
    back();
    await Promise.resolve();
    expect(show()).toEqual([null, 'notes']);
  });

  it('folded after its list was touched, the list shows, and the page is still there', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    const { key } = topEntry()!;
    touched(0);
    setTwo(false);
    expect(show()).toEqual([null, 'notes']);
    setTwo(true);
    expect(show()).toEqual(['notes', 'note 3']);
    expect(topEntry()!.key).toBe(key);
  });

  it('another line of the list takes the place of the page', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    touched(0);
    open(4);
    expect(kinds()).toEqual(['note']);
    expect(show()).toEqual(['notes', 'note 4']);
  });

  it('a page that does not let go stays, whatever is chosen in the list', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    let answer = false;
    guardLeave(topEntry()!.key, async () => answer);
    touched(0);
    open(4);
    await new Promise((r) => setTimeout(r));
    expect(show()).toEqual(['notes', 'note 3']);
    answer = true;
    touched(0);
    open(4);
    await new Promise((r) => setTimeout(r));
    expect(show()).toEqual(['notes', 'note 4']);
  });

  it('the search opens on the left, and closes without the page', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    touched(0);
    push({ kind: 'search', of: 'memo' });
    expect(show()).toEqual(['search', 'note 3']);
    open(5);
    expect(show()).toEqual(['search', 'note 5']);
    expect(back()).toBe(true);
    await Promise.resolve();
    expect(show()).toEqual(['notes', 'note 5']);
  });

  it('a list opened from a page has that page beside it', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    push({ kind: 'search', query: 'Camille' });
    expect(show()).toEqual(['search', 'note 3']);
    push({ kind: 'meeting', id: 'a' });
    expect(show()).toEqual(['search', 'meeting a']);
  });

  it('back leaves a page opened from a page, never the one beside its list', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    push({ kind: 'history', id: 3 });
    expect(wayBack('notes')!.to).toEqual({ kind: 'note', id: 3 });
    back();
    await Promise.resolve();
    expect(show()).toEqual(['notes', 'note 3']);
    expect(wayBack('notes')).toBeUndefined();
    expect(back()).toBe(true);
    expect([nav.tab, ...show()]).toEqual(['today', null, 'today']);
  });

  it('the settings go with their parts', async () => {
    setTwo(true);
    push({ kind: 'settings' });
    expect(show()).toEqual(['settings', null]);
    push({ kind: 'settings', part: 'about' });
    expect(show()).toEqual(['settings', 'settings about']);
    back();
    await Promise.resolve();
    expect(kinds()).toEqual([]);
  });

  it('a page that takes the whole screen has it', () => {
    setTwo(true);
    push({ kind: 'sync' });
    push({ kind: 'link' });
    expect(show()).toEqual([null, 'link']);
  });

  it('what a notification opens leaves nothing', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    touched(0);
    onTop();
    push({ kind: 'meeting', id: 'a' });
    expect(kinds()).toEqual(['note', 'meeting']);
  });

  it('a second tap on a tab keeps the page beside the list', async () => {
    setTwo(true);
    await switchTab('notes');
    open(3);
    expect(await switchTab('notes')).toBe('top');
    expect(kinds()).toEqual(['note']);
  });
});
