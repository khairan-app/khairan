// Rows checked in a list (meetings, projects) for an action on several at once. Only rows shown
// count: when the list changes (search, filters), the rows no longer shown leave the selection,
// so that an action never reaches a row the user cannot see.

import { createSubscriber } from 'svelte/reactivity';

export type Selection<Id> = {
  /** Checked ids, in the order they were checked. */
  readonly ids: Id[];
  readonly size: number;
  has(id: Id): boolean;
  toggle(id: Id, on: boolean): void;
  /** Checks every row shown (`on`), or none. */
  all(shown: Id[], on: boolean): void;
  clear(): void;
  /** Keeps only the rows still shown. */
  keep(shown: Id[]): void;
};

export function createSelection<Id>(): Selection<Id> {
  let ids = $state<Id[]>([]);
  return {
    get ids() {
      return ids;
    },
    get size() {
      return ids.length;
    },
    has: (id) => ids.includes(id),
    toggle(id, on) {
      if (on && !ids.includes(id)) ids = [...ids, id];
      else if (!on && ids.includes(id)) ids = ids.filter((x) => x !== id);
    },
    all(shown, on) {
      ids = on ? [...shown] : [];
    },
    clear() {
      if (ids.length) ids = [];
    },
    keep(shown) {
      const still = ids.filter((x) => shown.includes(x));
      if (still.length !== ids.length) ids = still;
    },
  };
}

/**
 * Escape clears the selection, unless a window (dialog, palette) is open: Escape is theirs then.
 * Returns whether it did.
 */
export function escapeClears(e: KeyboardEvent, selection: Selection<unknown>): boolean {
  if (e.key !== 'Escape' || e.defaultPrevented || !selection.size || document.querySelector('dialog[open]')) return false;
  selection.clear();
  return true;
}

/** A [`Selection`] for long lists, with the row a ⇧-click extends from. */
export type RowSelection<Id> = Selection<Id> & {
  /** The row a ⇧-click extends from: the last one toggled, or opened (`anchor = id`). */
  anchor: Id | null;
  /**
   * ⇧-click on `to`: adds the rows of `shown` from the anchor (else `from`, else `to` alone) to
   * `to`, both included. The anchor stays, as in a file manager.
   */
  extend(shown: Id[], to: Id, from?: Id | null): void;
};

/**
 * A selection for lists of thousands of rows (notes, #1242). `has(id)` makes the row reading it
 * depend on that id alone, so checking one row re-renders that row only, not the 10,000 others;
 * `size` and `ids` are for the selection bar. Lookups are a `Set`, never a scan of the list.
 */
export function createRowSelection<Id>(): RowSelection<Id> {
  const chosen = new Set<Id>();
  /** Bumped on every change: what reads `ids` or `size` follows it. */
  let rev = $state(0);
  /** One subscriber per row shown that reads `has`, and the callback that tells it its id changed. */
  const watchers = new Map<Id, () => void>();
  const tell = new Map<Id, () => void>();
  const watch = (id: Id) => {
    let w = watchers.get(id);
    if (!w) {
      const self: () => void = createSubscriber((update) => {
        tell.set(id, update);
        return () => {
          if (tell.get(id) === update) tell.delete(id);
          if (watchers.get(id) === self) watchers.delete(id);
        };
      });
      watchers.set(id, (w = self));
    }
    w();
  };
  const changed = (ids: Iterable<Id>) => {
    let any = false;
    for (const id of ids) {
      tell.get(id)?.();
      any = true;
    }
    if (any) rev++;
  };
  const set = (id: Id, on: boolean): boolean => {
    if (on === chosen.has(id)) return false;
    if (on) chosen.add(id);
    else chosen.delete(id);
    return true;
  };
  const selection: RowSelection<Id> = {
    anchor: null,
    get ids() {
      void rev;
      return [...chosen];
    },
    get size() {
      void rev;
      return chosen.size;
    },
    has(id) {
      watch(id);
      return chosen.has(id);
    },
    toggle(id, on) {
      selection.anchor = id;
      if (set(id, on)) changed([id]);
    },
    all(shown, on) {
      const flipped = on ? shown.filter((id) => set(id, true)) : [...chosen];
      if (!on) chosen.clear();
      changed(flipped);
    },
    clear() {
      if (!chosen.size) return;
      const was = [...chosen];
      chosen.clear();
      changed(was);
    },
    keep(shown) {
      if (!chosen.size) return;
      const still = new Set(shown);
      const gone = [...chosen].filter((id) => !still.has(id));
      for (const id of gone) chosen.delete(id);
      changed(gone);
      if (selection.anchor !== null && !still.has(selection.anchor)) selection.anchor = null;
    },
    extend(shown, to, from = null) {
      const start = selection.anchor ?? from;
      const i = start === null ? -1 : shown.indexOf(start);
      const j = shown.indexOf(to);
      if (j < 0) return;
      if (i < 0) {
        selection.toggle(to, true);
        return;
      }
      if (selection.anchor === null) selection.anchor = start;
      const [a, b] = i <= j ? [i, j] : [j, i];
      changed(shown.slice(a, b + 1).filter((id) => set(id, true)));
    },
  };
  return selection;
}
