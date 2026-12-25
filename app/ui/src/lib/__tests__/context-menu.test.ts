import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ContextMenu from '../components/ContextMenu.svelte';
import type { MenuItem } from '../components/Menu.svelte';
import { closeContextMenu, contextMenu, openContextMenu } from '../contextMenu.svelte';

// The right-click menu shared by every list: opened at the pointer, kept inside the window, driven by
// the keyboard as the « … » menus, and closed as soon as the user does something else.
describe('ContextMenu', () => {
  let app: ReturnType<typeof mount>;
  let target: HTMLElement;
  let list: HTMLElement;
  let row: HTMLAnchorElement;
  let rename: ReturnType<typeof vi.fn<() => void>>;
  let remove: ReturnType<typeof vi.fn<() => void>>;

  const menus = () => [...document.querySelectorAll<HTMLElement>('[role=menu]')];
  const host = () => document.querySelector<HTMLElement>('[data-context-menu]')!;
  const focused = () => document.activeElement?.textContent?.trim();
  const items = (): MenuItem[] => [
    { label: 'Ouvrir', action: () => {}, disabled: true },
    { label: 'Renommer…', action: rename },
    { label: 'Supprimer', action: remove, danger: true, separatorBefore: true },
  ];
  async function settle() {
    for (let i = 0; i < 4; i++) await tick();
    flushSync();
  }
  function key(k: string) {
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
    flushSync();
  }
  async function rightClick(clientX = 40, clientY = 50, label = 'Actions sur « Atelier Nova »'): Promise<MouseEvent> {
    const e = new MouseEvent('contextmenu', { clientX, clientY, bubbles: true, cancelable: true });
    row.addEventListener('contextmenu', (ev) => openContextMenu(ev, label, items()), { once: true });
    row.dispatchEvent(e);
    await settle();
    return e;
  }

  beforeEach(() => {
    rename = vi.fn<() => void>();
    remove = vi.fn<() => void>();
    target = document.createElement('div');
    list = document.createElement('div');
    row = document.createElement('a');
    row.href = '#/notes/1';
    row.textContent = 'Atelier Nova';
    list.appendChild(row);
    document.body.append(list, target);
    app = mount(ContextMenu, { target });
    flushSync();
  });
  afterEach(async () => {
    closeContextMenu();
    await settle();
    await unmount(app);
    target.remove();
    list.remove();
  });

  it('opens at the pointer and prevents the system menu', async () => {
    const e = await rightClick();
    expect(e.defaultPrevented).toBe(true);
    expect(menus()).toHaveLength(1);
    expect(menus()[0].getAttribute('aria-label')).toBe('Actions sur « Atelier Nova »');
    expect(host().style.left).toBe('40px');
    expect(host().style.top).toBe('50px');
  });

  it('stays inside the window near the bottom right corner', async () => {
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(250);
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(300);
    await rightClick(innerWidth - 5, innerHeight - 5);
    expect(host().style.left).toBe(`${innerWidth - 258}px`);
    expect(host().style.top).toBe(`${innerHeight - 308}px`);
  });

  it('never starts outside a window smaller than it', async () => {
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(5000);
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(5000);
    await rightClick(100, 100);
    expect(host().style.left).toBe('8px');
    expect(host().style.top).toBe('8px');
  });

  it('opened from the keyboard, it goes under the row', async () => {
    row.getBoundingClientRect = () => new DOMRect(24, 80, 200, 40);
    await rightClick(0, 0);
    expect(host().style.left).toBe('24px');
    expect(host().style.top).toBe('120px');
  });

  it('is driven by the arrows, and Enter runs an entry then closes', async () => {
    await rightClick();
    // Nothing is highlighted until the user moves.
    expect(document.activeElement).toBe(menus()[0]);
    key('ArrowDown');
    expect(focused()).toBe('Renommer…');
    key('ArrowDown');
    expect(focused()).toBe('Supprimer');
    key('ArrowUp');
    // Enter on a focused button is a click.
    (document.activeElement as HTMLButtonElement).click();
    await settle();
    expect(rename).toHaveBeenCalledOnce();
    expect(contextMenu.current).toBeNull();
    expect(menus()).toHaveLength(0);
  });

  it('goes to the last entry with ArrowUp first', async () => {
    await rightClick();
    key('ArrowUp');
    expect(focused()).toBe('Supprimer');
  });

  it('closes on Escape, puts the focus back on the row, and goes no further', async () => {
    const seen = vi.fn();
    window.addEventListener('keydown', seen);
    await rightClick();
    key('Escape');
    await settle();
    window.removeEventListener('keydown', seen);
    expect(menus()).toHaveLength(0);
    expect(document.activeElement).toBe(row);
    expect(seen).not.toHaveBeenCalled();
  });

  it('closes on Tab from the row, whose list the user goes on in', async () => {
    await rightClick();
    key('ArrowDown');
    key('Tab');
    await settle();
    expect(menus()).toHaveLength(0);
    expect(document.activeElement).toBe(row);
  });

  it.each<[string, () => void]>([
    ['a press elsewhere', () => document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }))],
    [
      'a scroll that moves the row',
      () => {
        row.getBoundingClientRect = () => new DOMRect(0, -40, 200, 40);
        list.dispatchEvent(new Event('scroll'));
      },
    ],
    ['a resize', () => window.dispatchEvent(new Event('resize'))],
    [
      'a route change',
      () => {
        history.replaceState(null, '', '#/ailleurs');
        window.dispatchEvent(new Event('hashchange'));
      },
    ],
    ['the window losing the focus', () => window.dispatchEvent(new Event('blur'))],
  ])('closes on %s', async (_, what) => {
    await rightClick();
    expect(contextMenu.current).not.toBeNull();
    what();
    expect(contextMenu.current).toBeNull();
  });

  it('stays open when the end of an earlier scroll is reported after the right-click', async () => {
    await rightClick();
    list.dispatchEvent(new Event('scroll'));
    expect(contextMenu.current).not.toBeNull();
  });

  it('stays open when an earlier change of address is reported after the right-click', async () => {
    history.replaceState(null, '', '#/projects/7');
    await rightClick();
    window.dispatchEvent(new Event('hashchange'));
    expect(contextMenu.current).not.toBeNull();
  });

  it('stays open when something else scrolls (a live transcript), or on a press inside', async () => {
    await rightClick();
    target.dispatchEvent(new Event('scroll'));
    menus()[0].dispatchEvent(new Event('pointerdown', { bubbles: true }));
    expect(contextMenu.current).not.toBeNull();
  });

  it('is replaced by a second right-click', async () => {
    await rightClick();
    await rightClick(60, 70, 'Actions sur « Point Cygne »');
    expect(menus()).toHaveLength(1);
    expect(menus()[0].getAttribute('aria-label')).toBe('Actions sur « Point Cygne »');
    expect(document.activeElement).toBe(menus()[0]);
  });

  it('leaves the focus alone when the row has gone', async () => {
    await rightClick();
    row.remove();
    key('Escape');
    await settle();
    expect(menus()).toHaveLength(0);
  });
});
