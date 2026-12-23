// The right-click menu: one for the whole window, shown by `ContextMenu.svelte`. A row builds its
// entries when it is right-clicked, never before: lists hold thousands of rows.
import type { MenuItem } from './components/Menu.svelte';
import { t } from './i18n.svelte';

export type ContextMenuState = {
  items: MenuItem[];
  /** Where it was asked for, in the window. */
  x: number;
  y: number;
  /** What the menu acts on, for screen readers. */
  label: string;
  /** What had the click: gets the focus back when the menu closes. */
  opener: HTMLElement | null;
};

class ContextMenuHolder {
  current = $state.raw<ContextMenuState | null>(null);
}
export const contextMenu = new ContextMenuHolder();

/** Shows `items` where `e` (a `contextmenu` event) happened, instead of the system's menu. */
export function openContextMenu(e: MouseEvent, label: string, items: MenuItem[]): void {
  e.preventDefault();
  const at = e.currentTarget instanceof HTMLElement ? e.currentTarget : null;
  const hit = e.target instanceof Element ? e.target.closest<HTMLElement>('a, button, [tabindex]') : null;
  const opener = hit ?? at;
  let { clientX: x, clientY: y } = e;
  // The keyboard's menu key gives no position in some webviews: under the row then.
  if (!x && !y && opener) {
    const r = opener.getBoundingClientRect();
    x = r.left;
    y = r.bottom;
  }
  contextMenu.current = { items, x, y, label, opener };
}

export function closeContextMenu(refocus = false): void {
  const was = contextMenu.current;
  if (!was) return;
  // Before the menu leaves the page, so that the focus never falls to <body>.
  if (refocus && was.opener?.isConnected) was.opener.focus({ preventScroll: true });
  contextMenu.current = null;
}

/** Whether the row is checked in its list, and what checks or unchecks it. */
export type RowSelect = { selected: boolean; toggle: () => void };

/** « Sélectionner », in the menus of the lists whose rows can be checked. */
export const selectItem = (s: RowSelect): MenuItem => ({ label: s.selected ? t('Désélectionner') : t('Sélectionner'), icon: 'checkcircle', action: s.toggle });
