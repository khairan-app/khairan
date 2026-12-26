// The core sends no event for a change of an action: the screens that show actions are told here.
import { onActionUndone } from '../lib/actionUndo';
import type { Action } from '../lib/types';

/** `open`, `done`: ticked on a line, which already shows it. `changed`: anything else. */
export type ActionChange = Action['status'] | 'changed';
type Reload = (id: number, how: ActionChange) => unknown;
const listeners = new Set<Reload>();

/** Runs `reload` once an action was changed, removed or brought back anywhere in the app. */
export function onActions(reload: Reload): () => void {
  listeners.add(reload);
  const off = onActionUndone((id) => reload(id, 'changed'));
  return () => {
    listeners.delete(reload);
    off();
  };
}
export function announceActions(id: number, how: ActionChange = 'changed'): void {
  for (const reload of listeners) void reload(id, how);
}

/**
 * A list after a tick: the action stays where it was, as done or not done (a line that left under
 * the finger would make the next tap land on another). `null`: the list has to be read again.
 */
export function ticked(list: readonly Action[], id: number, how: ActionChange): Action[] | null {
  if (how === 'changed' || !list.some((a) => a.id === id)) return null;
  return list.map((a) => (a.id === id ? { ...a, status: how } : a));
}
