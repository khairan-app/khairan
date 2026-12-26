// Ticking an action is said in a message with « Annuler » (#1257), on every screen with an action
// list. The message outlives its screen: the undo writes the status and nothing else (a correction
// or the agent's check made meanwhile stays; an action that is gone is left alone, ids are never
// reused), then tells the screen now shown to reload, since the core sends no event for a status.
import { api } from './api';
import { t } from './i18n.svelte';
import type { Action } from './types';
import { dismissToast, toast, toastError, toasts } from './ui.svelte';

/** Messages kept on screen at once: ticking down a list must not cover it. */
const MAX_MESSAGES = 3;
/** Time enough to reach « Annuler » with the keyboard, from the action the focus went on to. */
const DURATION_MS = 10_000;
const MAX_TEXT = 60;

/** The message of each action, and the number of its latest status change. */
const messages = new Map<number, number>();
const changes = new Map<number, number>();

const listeners = new Set<(id: number) => unknown>();

/** Runs `reload` after an « Annuler »: a screen calls it from `onMount` and returns the result. */
export function onActionUndone(reload: (id: number) => unknown): () => void {
  listeners.add(reload);
  return () => listeners.delete(reload);
}

/**
 * Called before a new status is written: an earlier « Annuler » of this action would undo the wrong
 * change, so its message goes. Returns what shows the new one once the status is written, unless the
 * action has been changed again meanwhile. `short`: the message without the action's text (the phone's
 * lists show it struck through just above).
 */
export function actionChange(a: Pick<Action, 'id' | 'text'>, done: boolean, short?: string): () => void {
  const n = (changes.get(a.id) ?? 0) + 1;
  changes.set(a.id, n);
  dismissToast(messages.get(a.id) ?? 0);
  return () => {
    if (changes.get(a.id) !== n) return;
    const chars = Array.from(a.text);
    const text = chars.length > MAX_TEXT ? `${chars.slice(0, MAX_TEXT).join('').trimEnd()}…` : a.text;
    const said = short ?? (done ? t('Action marquée comme faite. « {text} »', { text }) : t('Action rouverte. « {text} »', { text }));
    const run = () => void undo(a.id, done ? 'open' : 'done');
    messages.set(a.id, toast(said, 'info', { action: { label: t('Annuler'), run }, duration: DURATION_MS }));
    const shown = toasts.list.filter((m) => [...messages.values()].includes(m.id));
    for (const old of shown.slice(0, -MAX_MESSAGES)) dismissToast(old.id);
  };
}

async function undo(id: number, status: Action['status']): Promise<void> {
  try {
    await api.setActionStatus(id, status);
  } catch (e) {
    toastError(e);
    return;
  }
  for (const reload of listeners) await reload(id);
}
