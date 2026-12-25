// Ticking a box of a note from « Décisions & actions » (#1324) is said as for an action
// (`actionUndo`): a message with « Annuler ». The message outlives the screen: the undo reads the
// note's revision again and ticks back that very box, which the core only does when it is still
// there, then tells the screen now shown to reload.
import { api } from './api';
import { MEMO_CONFLICT, apiError } from './errors';
import { t } from './i18n.svelte';
import { dismissToast, toast, toastError, toasts } from './ui.svelte';

const MAX_MESSAGES = 3;
const DURATION_MS = 10_000;
const MAX_TEXT = 60;

/** A box as the list showed it: its note, its line and its words. */
export type BoxRef = { id: number; line: number; text: string };

const keyOf = (b: BoxRef) => `${b.id}:${b.line}`;
/** The message of each box, and the number of its latest change. */
const messages = new Map<string, number>();
const changes = new Map<string, number>();
const listeners = new Set<(key: string) => unknown>();

/** Runs `reload` after an « Annuler »: a screen calls it from `onMount` and returns the result. */
export function onNoteBoxUndone(reload: (key: string) => unknown): () => void {
  listeners.add(reload);
  return () => listeners.delete(reload);
}

/** What says a tick or an untick that could not be written. */
export function boxError(e: unknown): void {
  toastError(apiError(e).code === MEMO_CONFLICT ? t('Cette note a changé : la case n’a pas été modifiée.') : e);
}

/** Called before a box is written; returns what shows the message once it is. */
export function boxChange(b: BoxRef, done: boolean): () => void {
  const key = keyOf(b);
  const n = (changes.get(key) ?? 0) + 1;
  changes.set(key, n);
  dismissToast(messages.get(key) ?? 0);
  return () => {
    if (changes.get(key) !== n) return;
    const chars = Array.from(b.text);
    const text = chars.length > MAX_TEXT ? `${chars.slice(0, MAX_TEXT).join('').trimEnd()}…` : b.text;
    const said = done ? t('Case cochée. « {text} »', { text }) : t('Case décochée. « {text} »', { text });
    const run = () => void undo(b, !done);
    messages.set(key, toast(said, 'info', { action: { label: t('Annuler'), run }, duration: DURATION_MS }));
    const shown = toasts.list.filter((m) => [...messages.values()].includes(m.id));
    for (const old of shown.slice(0, -MAX_MESSAGES)) dismissToast(old.id);
  };
}

async function undo(b: BoxRef, done: boolean): Promise<void> {
  try {
    const { revision } = await api.getMemo(b.id);
    await api.tickNoteBox(b.id, { revision, line: b.line, text: b.text, done });
  } catch (e) {
    boxError(e);
  }
  for (const reload of listeners) await reload(keyOf(b));
}
