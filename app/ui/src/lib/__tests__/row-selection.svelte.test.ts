// Selection of several notes (#1242): ⌘-click toggles, ⇧-click extends from the anchor, select
// all, clear, rows leaving the list leave the selection; and, in a list of 10,000 rows, a change
// re-runs only the rows whose state changed.
import { describe, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import { createRowSelection } from '../selection.svelte';

const ids = (n: number) => Array.from({ length: n }, (_, i) => i + 1);

/** One effect per row reading `has`, as the list's rows do; how many times each one ran. */
function mountRows(selection: ReturnType<typeof createRowSelection<number>>, rows: number[]) {
  const runs = new Map<number, number>();
  const shown = new Map<number, boolean>();
  const stop = $effect.root(() => {
    for (const id of rows) {
      $effect(() => {
        shown.set(id, selection.has(id));
        runs.set(id, (runs.get(id) ?? 0) + 1);
      });
    }
  });
  flushSync();
  const reset = () => rows.forEach((id) => runs.set(id, 0));
  const rerun = () => rows.filter((id) => (runs.get(id) ?? 0) > 0);
  return { shown, stop, reset, rerun };
}

describe('createRowSelection', () => {
  it('toggles, extends a range from the anchor, selects all and clears', () => {
    const s = createRowSelection<number>();
    const shown = ids(10);
    s.toggle(3, true);
    s.toggle(7, true);
    expect(s.ids).toEqual([3, 7]);
    expect(s.anchor).toBe(7);
    s.toggle(3, false);
    expect(s.ids).toEqual([7]);
    expect(s.anchor).toBe(3);
    // ⇧-click from the anchor (3) to 5, either way round; the anchor stays.
    s.extend(shown, 5);
    expect([...s.ids].sort((a, b) => a - b)).toEqual([3, 4, 5, 7]);
    s.extend(shown, 1);
    expect([...s.ids].sort((a, b) => a - b)).toEqual([1, 2, 3, 4, 5, 7]);
    expect(s.anchor).toBe(3);
    s.all(shown, true);
    expect(s.size).toBe(10);
    s.clear();
    expect(s.size).toBe(0);
    expect(s.ids).toEqual([]);
  });

  it('extends from the note open when nothing was clicked yet, and from nowhere selects the row alone', () => {
    const s = createRowSelection<number>();
    const shown = ids(6);
    s.extend(shown, 4, 2);
    expect(s.ids).toEqual([2, 3, 4]);
    expect(s.anchor).toBe(2);
    const t = createRowSelection<number>();
    t.extend(shown, 4, 99);
    expect(t.ids).toEqual([4]);
    // A row not shown is never selected.
    t.extend(shown, 99);
    expect(t.ids).toEqual([4]);
  });

  it('drops the rows no longer shown, and the anchor with them', () => {
    const s = createRowSelection<number>();
    s.all(ids(5), true);
    s.toggle(5, true);
    s.keep([1, 2, 3]);
    expect(s.ids).toEqual([1, 2, 3]);
    expect(s.anchor).toBeNull();
  });

  it('re-runs only the rows whose state changed, in a list of 10,000', () => {
    const s = createRowSelection<number>();
    const rows = ids(10_000);
    const m = mountRows(s, rows);
    expect(m.shown.get(42)).toBe(false);

    m.reset();
    s.toggle(42, true);
    flushSync();
    expect(m.rerun()).toEqual([42]);
    expect(m.shown.get(42)).toBe(true);

    m.reset();
    s.toggle(43, true);
    s.toggle(42, false);
    flushSync();
    expect(m.rerun()).toEqual([42, 43]);

    // A range: the rows added, nothing else (43 was already in it).
    m.reset();
    s.toggle(40, true);
    s.extend(rows, 45);
    flushSync();
    expect(m.rerun()).toEqual([40, 41, 42, 44, 45]);

    m.reset();
    s.clear();
    flushSync();
    expect(m.rerun()).toEqual([40, 41, 42, 43, 44, 45]);
    expect([...m.shown.values()].some(Boolean)).toBe(false);

    // Toggling a row already in that state re-runs nothing.
    m.reset();
    s.toggle(7, false);
    flushSync();
    expect(m.rerun()).toEqual([]);
    m.stop();
  });

  it('keeps `size` and `ids` reactive for the selection bar', () => {
    const s = createRowSelection<number>();
    const seen: number[] = [];
    const stop = $effect.root(() => {
      $effect(() => {
        seen.push(s.size);
      });
    });
    flushSync();
    s.toggle(1, true);
    flushSync();
    s.all([1, 2, 3], true);
    flushSync();
    s.clear();
    flushSync();
    expect(seen).toEqual([0, 1, 3, 0]);
    stop();
  });
});
