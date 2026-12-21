// What the user is told after deleting a note (#1169): « Annuler » only when it went to the trash.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { announceMemoDeletion } from '../memoDeletion';
import { toasts } from '../ui.svelte';

beforeEach(() => {
  toasts.list = [];
});

describe('announceMemoDeletion', () => {
  it('a note moved to the trash offers « Annuler », which restores it', () => {
    const undo = vi.fn();
    announceMemoDeletion({ trashed: true }, undo);
    expect(toasts.list.map((x) => [x.text, x.action?.label])).toEqual([['Note déplacée dans la corbeille.', 'Annuler']]);
    toasts.list[0].action!.run();
    expect(undo).toHaveBeenCalledOnce();
  });

  it('a blank note deleted outright offers nothing to undo', () => {
    const undo = vi.fn();
    announceMemoDeletion({ trashed: false }, undo);
    expect(toasts.list.map((x) => [x.text, x.action])).toEqual([['Note vide supprimée.', undefined]]);
    expect(undo).not.toHaveBeenCalled();
  });
});
